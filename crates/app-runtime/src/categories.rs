//! Per-account categories: the Exchange master category list, local hints and
//! name helpers.

use std::collections::{HashMap, HashSet};

use mail_agent_ews::{
    FolderRef, MailError, UserConfigurationName, decode_category_list, encode_category_list,
    types::MasterCategory,
};
use mail_agent_intel::{CategoryHint, category_name_key, validate_category_name};
use mail_agent_store::{CategoryMeta, Store, now_millis};
use serde::{Deserialize, Serialize};

use crate::Mailbox;
use crate::presentation::{self, CategoryColor};

pub const CATEGORY_LIST_NAME: &str = "CategoryList";
const MAX_DESCRIPTION_CHARS: usize = 300;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryDef {
    pub name: String,
    pub color: CategoryColor,
    pub description: String,
    pub ai_enabled: bool,
    pub count: u64,
    /// `exchange` when the master list is writable, `local` otherwise.
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UncataloguedCategory {
    pub name: String,
    pub count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoriesResponse {
    pub categories: Vec<CategoryDef>,
    pub uncatalogued: Vec<UncataloguedCategory>,
    pub source: String,
}

#[derive(Debug, Clone, Default)]
pub struct CategoriesSnapshot {
    pub categories: Vec<CategoryDef>,
    pub uncatalogued: Vec<UncataloguedCategory>,
    pub source: String,
    /// Normalized name key to resolved color (master list and local colors).
    pub colors: HashMap<String, CategoryColor>,
    pub hints: Vec<CategoryHint>,
}

pub fn parse_color(value: &str) -> Option<CategoryColor> {
    match value.trim().to_ascii_lowercase().as_str() {
        "red" => Some(CategoryColor::Red),
        "orange" => Some(CategoryColor::Orange),
        "yellow" => Some(CategoryColor::Yellow),
        "green" => Some(CategoryColor::Green),
        "teal" => Some(CategoryColor::Teal),
        "blue" => Some(CategoryColor::Blue),
        "purple" => Some(CategoryColor::Purple),
        "pink" => Some(CategoryColor::Pink),
        "gray" | "grey" => Some(CategoryColor::Gray),
        "brown" => Some(CategoryColor::Brown),
        _ => None,
    }
}

pub fn color_name(color: CategoryColor) -> &'static str {
    match color {
        CategoryColor::Red => "red",
        CategoryColor::Orange => "orange",
        CategoryColor::Yellow => "yellow",
        CategoryColor::Green => "green",
        CategoryColor::Teal => "teal",
        CategoryColor::Blue => "blue",
        CategoryColor::Purple => "purple",
        CategoryColor::Pink => "pink",
        CategoryColor::Gray => "gray",
        CategoryColor::Brown => "brown",
    }
}

/// Canonical preset written for each design color (Microsoft's table).
pub fn preset_for_color(color: CategoryColor) -> u8 {
    match color {
        CategoryColor::Red => 0,
        CategoryColor::Orange => 1,
        CategoryColor::Brown => 2,
        CategoryColor::Yellow => 3,
        CategoryColor::Green => 4,
        CategoryColor::Teal => 5,
        CategoryColor::Blue => 7,
        CategoryColor::Purple => 8,
        CategoryColor::Pink => 9,
        CategoryColor::Gray => 12,
    }
}

pub fn color_for_preset(preset: u8) -> CategoryColor {
    presentation::color_from_preset(preset)
}

fn folder_ref() -> FolderRef<'static> {
    FolderRef::distinguished("calendar")
}

fn config_name() -> UserConfigurationName<'static> {
    UserConfigurationName {
        name: CATEGORY_LIST_NAME,
        folder: folder_ref(),
    }
}

/// Read and decode the Exchange `CategoryList` user configuration.
pub(crate) async fn read_master(
    mailbox: &Mailbox,
) -> Result<(Vec<MasterCategory>, Option<String>), MailError> {
    let mut client = mailbox.client.lock().await;
    let configuration = client.get_user_configuration(config_name()).await?;
    let xml_data = configuration
        .xml_data
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .ok_or(MailError::Missing("XmlData"))?;
    let categories = decode_category_list(xml_data)?;
    Ok((categories, configuration.change_key))
}

fn is_change_key_conflict(error: &MailError) -> bool {
    let Some(code) = error.ews_code() else {
        return false;
    };
    let lower = code.to_ascii_lowercase();
    lower.contains("conflict")
        || lower.contains("changekey")
        || lower.contains("stale")
        || lower.contains("outdated")
}

pub(crate) enum CategoryWriteError {
    Conflict,
    Ambiguous,
    Definite(String),
}

/// Update the master category list, re-reading and retrying once on a change-key
/// conflict. The mutation must be idempotent by name.
pub(crate) async fn write_master<F>(
    mailbox: &Mailbox,
    mut mutate: F,
) -> Result<Vec<MasterCategory>, CategoryWriteError>
where
    F: FnMut(&mut Vec<MasterCategory>) -> Result<(), String>,
{
    for attempt in 0..2 {
        let (mut list, change_key) = read_master(mailbox).await.map_err(|_| {
            CategoryWriteError::Definite("Your category list could not be read.".to_owned())
        })?;
        mutate(&mut list).map_err(CategoryWriteError::Definite)?;
        let encoded = encode_category_list(&list);
        let result = {
            let mut client = mailbox.client.lock().await;
            client
                .update_user_configuration(config_name(), &encoded, change_key.as_deref())
                .await
        };
        match result {
            Ok(()) => return Ok(list),
            Err(error) if is_change_key_conflict(&error) && attempt == 0 => continue,
            Err(error) if is_change_key_conflict(&error) => {
                return Err(CategoryWriteError::Conflict);
            }
            Err(error) if error.may_have_succeeded() => {
                return Err(CategoryWriteError::Ambiguous);
            }
            Err(_) => {
                return Err(CategoryWriteError::Definite(
                    "Your category list is not writable.".to_owned(),
                ));
            }
        }
    }
    Err(CategoryWriteError::Conflict)
}

pub fn new_category_guid() -> String {
    let mut bytes = [0u8; 16];
    let _ = getrandom::fill(&mut bytes);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format!(
        "{{{:02X}{:02X}{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3],
        bytes[4],
        bytes[5],
        bytes[6],
        bytes[7],
        bytes[8],
        bytes[9],
        bytes[10],
        bytes[11],
        bytes[12],
        bytes[13],
        bytes[14],
        bytes[15]
    )
}

/// Build a snapshot from the store and an optional master list. `None` means
/// the master list is not writable, so local metadata is the source of truth.
pub fn build_snapshot(store: &Store, master: Option<&[MasterCategory]>) -> CategoriesSnapshot {
    let meta = store.list_category_meta().unwrap_or_default();
    let meta_map: HashMap<String, &CategoryMeta> = meta
        .iter()
        .map(|entry| (entry.name_key.clone(), entry))
        .collect();
    let counts: HashMap<String, u64> = store
        .category_item_counts()
        .unwrap_or_default()
        .into_iter()
        .map(|(key, count)| (key, u64::try_from(count).unwrap_or(0)))
        .collect();

    let mut categories = Vec::new();
    let mut colors = HashMap::new();
    let mut hints = Vec::new();
    let mut seen = HashSet::new();

    if let Some(master) = master {
        for entry in master {
            let name = entry.name.trim();
            let key = category_name_key(name);
            if key.is_empty() || !seen.insert(key.clone()) {
                continue;
            }
            let local = meta_map.get(&key).copied();
            let color = color_for_preset(entry.color);
            let description = local
                .map(|meta| meta.description.clone())
                .unwrap_or_default();
            let ai_enabled = local.map(|meta| meta.ai_enabled).unwrap_or(true);
            categories.push(CategoryDef {
                name: name.to_owned(),
                color,
                description: description.clone(),
                ai_enabled,
                count: *counts.get(&key).unwrap_or(&0),
                source: "exchange".to_owned(),
            });
            colors.insert(key, color);
            if ai_enabled {
                hints.push(CategoryHint {
                    name: name.to_owned(),
                    description,
                    ai_enabled,
                });
            }
        }
    } else {
        for local in &meta {
            let key = if local.name_key.trim().is_empty() {
                category_name_key(&local.name)
            } else {
                local.name_key.clone()
            };
            if key.is_empty() || !seen.insert(key.clone()) {
                continue;
            }
            let color = local
                .color
                .as_deref()
                .and_then(parse_color)
                .unwrap_or_else(|| presentation::category_color(&local.name));
            categories.push(CategoryDef {
                name: local.name.clone(),
                color,
                description: local.description.clone(),
                ai_enabled: local.ai_enabled,
                count: *counts.get(&key).unwrap_or(&0),
                source: "local".to_owned(),
            });
            colors.insert(key, color);
            if local.ai_enabled {
                hints.push(CategoryHint {
                    name: local.name.clone(),
                    description: local.description.clone(),
                    ai_enabled: true,
                });
            }
        }
    }

    // Names on messages that are not in the list (including old color words).
    let mut uncatalogued_map: HashMap<String, (String, u64)> = HashMap::new();
    for (raw_name, count) in store.raw_category_counts().unwrap_or_default() {
        let key = category_name_key(&raw_name);
        if key.is_empty() || colors.contains_key(&key) {
            continue;
        }
        let count = u64::try_from(count).unwrap_or(0);
        let entry = uncatalogued_map
            .entry(key)
            .or_insert_with(|| (raw_name.clone(), 0));
        entry.1 += count;
    }
    let mut uncatalogued: Vec<UncataloguedCategory> = uncatalogued_map
        .into_values()
        .map(|(name, count)| UncataloguedCategory { name, count })
        .collect();
    uncatalogued.sort_by_key(|left| left.name.to_lowercase());

    CategoriesSnapshot {
        categories,
        uncatalogued,
        source: if master.is_some() {
            "exchange".to_owned()
        } else {
            "local".to_owned()
        },
        colors,
        hints,
    }
}

/// Read the master list and build the current snapshot; any read failure falls
/// back to local metadata.
pub(crate) async fn load_snapshot(mailbox: &Mailbox) -> CategoriesSnapshot {
    match read_master(mailbox).await {
        Ok((list, _)) => build_snapshot(&mailbox.store, Some(&list)),
        Err(_) => build_snapshot(&mailbox.store, None),
    }
}

fn validation_error(error: CategoryWriteError) -> String {
    match error {
        CategoryWriteError::Conflict => {
            "Your categories changed in Outlook. Check your categories and try again.".to_owned()
        }
        CategoryWriteError::Ambiguous => {
            "Your category change may not have saved. Check your categories in Outlook before trying again.".to_owned()
        }
        CategoryWriteError::Definite(message) => message,
    }
}

fn validate_description(description: Option<&str>) -> Result<Option<String>, String> {
    let Some(description) = description else {
        return Ok(None);
    };
    let trimmed = description.trim();
    if trimmed.chars().count() > MAX_DESCRIPTION_CHARS {
        return Err("Use at most 300 characters for the hint.".into());
    }
    if trimmed.chars().any(|character| character == '\0') {
        return Err("The hint contains an invalid character.".into());
    }
    Ok(Some(trimmed.to_owned()))
}

/// Create a category or update its local fields/color. Renaming is not
/// supported (D11).
pub(crate) async fn save_category(
    mailbox: &Mailbox,
    name: &str,
    color_value: &str,
    description: Option<&str>,
    ai_enabled: Option<bool>,
) -> Result<CategoryDef, String> {
    let name = validate_category_name(name)?;
    let color = parse_color(color_value).ok_or("Choose a category color.")?;
    let description = validate_description(description)?;
    let key = category_name_key(&name);
    let existing = mailbox
        .store
        .get_category_meta(&name)
        .map_err(|_| "Could not read the category".to_owned())?;
    let now = now_millis();
    let stored_description = description
        .clone()
        .or_else(|| existing.as_ref().map(|meta| meta.description.clone()))
        .unwrap_or_default();
    let stored_ai_enabled = ai_enabled
        .or_else(|| existing.as_ref().map(|meta| meta.ai_enabled))
        .unwrap_or(true);

    let meta = |canonical: &str| CategoryMeta {
        name_key: key.clone(),
        name: canonical.to_owned(),
        description: stored_description.clone(),
        ai_enabled: stored_ai_enabled,
        color: Some(color_name(color).to_owned()),
        created_at: existing.as_ref().map_or(now, |meta| meta.created_at),
        updated_at: now,
    };

    let master = read_master(mailbox).await;
    match master {
        Ok(_) => {
            let canonical_hint = name.clone();
            let written = write_master(mailbox, |list| {
                if let Some(found) = list
                    .iter_mut()
                    .find(|entry| category_name_key(&entry.name) == key)
                {
                    found.color = preset_for_color(color);
                } else {
                    let mut created = MasterCategory::new(
                        canonical_hint.trim().to_owned(),
                        preset_for_color(color),
                    );
                    created
                        .attributes
                        .insert("guid".to_owned(), new_category_guid());
                    list.push(created);
                }
                Ok(())
            })
            .await;
            match written {
                Ok(list) => {
                    let canonical = list
                        .iter()
                        .find(|entry| category_name_key(&entry.name) == key)
                        .map(|entry| entry.name.clone())
                        .unwrap_or(name);
                    let meta = meta(&canonical);
                    mailbox
                        .store
                        .upsert_category_meta(&meta)
                        .map_err(|_| "Could not save the category".to_owned())?;
                    let snapshot = build_snapshot(&mailbox.store, Some(&list));
                    if let Some(found) = snapshot
                        .categories
                        .into_iter()
                        .find(|entry| category_name_key(&entry.name) == key)
                    {
                        return Ok(found);
                    }
                    Ok(CategoryDef {
                        name: canonical,
                        color,
                        description: stored_description,
                        ai_enabled: stored_ai_enabled,
                        count: 0,
                        source: "exchange".to_owned(),
                    })
                }
                Err(CategoryWriteError::Conflict) | Err(CategoryWriteError::Ambiguous) => Err(
                    validation_error(if matches!(written, Err(CategoryWriteError::Conflict)) {
                        CategoryWriteError::Conflict
                    } else {
                        CategoryWriteError::Ambiguous
                    }),
                ),
                Err(error) => {
                    // The list cannot be written: save the color locally.
                    let canonical = existing
                        .as_ref()
                        .map(|meta| meta.name.clone())
                        .unwrap_or(name);
                    let meta = meta(&canonical);
                    mailbox
                        .store
                        .upsert_category_meta(&meta)
                        .map_err(|_| "Could not save the category".to_owned())?;
                    let _ = error;
                    Ok(CategoryDef {
                        name: canonical,
                        color,
                        description: stored_description,
                        ai_enabled: stored_ai_enabled,
                        count: 0,
                        source: "local".to_owned(),
                    })
                }
            }
        }
        Err(_) => {
            // Local fallback: colors live only in category_meta.
            let canonical = existing
                .as_ref()
                .map(|meta| meta.name.clone())
                .unwrap_or(name);
            let meta = meta(&canonical);
            mailbox
                .store
                .upsert_category_meta(&meta)
                .map_err(|_| "Could not save the category".to_owned())?;
            let snapshot = build_snapshot(&mailbox.store, None);
            if let Some(found) = snapshot
                .categories
                .into_iter()
                .find(|entry| category_name_key(&entry.name) == key)
            {
                return Ok(found);
            }
            Ok(CategoryDef {
                name: canonical,
                color,
                description: stored_description,
                ai_enabled: stored_ai_enabled,
                count: 0,
                source: "local".to_owned(),
            })
        }
    }
}

/// Remove a category from the master list (items keep the text) and delete its
/// local metadata.
pub(crate) async fn delete_category(mailbox: &Mailbox, name: &str) -> Result<bool, String> {
    let name = validate_category_name(name)?;
    let key = category_name_key(&name);
    let master = read_master(mailbox).await;
    match master {
        Ok(_) => match write_master(mailbox, |list| {
            list.retain(|entry| category_name_key(&entry.name) != key);
            Ok(())
        })
        .await
        {
            Ok(_) => {
                let _ = mailbox.store.delete_category_meta(&name);
                Ok(true)
            }
            Err(CategoryWriteError::Conflict) | Err(CategoryWriteError::Ambiguous) => {
                Err(validation_error(if master.is_err() {
                    CategoryWriteError::Conflict
                } else {
                    CategoryWriteError::Ambiguous
                }))
            }
            Err(error) => Err(validation_error(error)),
        },
        Err(_) => {
            let removed = mailbox
                .store
                .delete_category_meta(&name)
                .map_err(|_| "Could not delete the category".to_owned())?;
            Ok(removed)
        }
    }
}

/// Enrich a conversation summary's category tags with resolved master colors.
pub fn enrich_summary(
    summary: &mut presentation::ConversationSummary,
    colors: &HashMap<String, CategoryColor>,
) {
    let Some(tags) = summary.category_tags.as_mut() else {
        return;
    };
    for tag in tags.iter_mut() {
        let key = category_name_key(&tag.name);
        tag.color = colors
            .get(&key)
            .copied()
            .unwrap_or_else(|| presentation::category_color(&tag.name));
    }
    summary.categories = tags.iter().map(|tag| tag.color).collect();
}

pub fn enrich_message(
    message: &mut presentation::MailMessage,
    colors: &HashMap<String, CategoryColor>,
) {
    let Some(tags) = message.category_tags.as_mut() else {
        return;
    };
    for tag in tags.iter_mut() {
        let key = category_name_key(&tag.name);
        tag.color = colors
            .get(&key)
            .copied()
            .unwrap_or_else(|| presentation::category_color(&tag.name));
    }
    message.categories = tags.iter().map(|tag| tag.color).collect();
}
