# Area 06: meetings and calendar

Class **W**. Sessions: A, B, C. Lease: `lease-write`. This is the main multi-user area.

## Purpose

The whole life of a meeting between the pair works in the app and matches Outlook: invitation, answers, updates, cancellation, and the calendar views and events behind them.

## Read first

[safety](../runbooks/safety.md) (meeting rules: pair only, at least 7 days out, at an hour nobody works, cancel at cleanup) · [fixtures](../runbooks/fixtures.md) · [oracle-and-timing](../runbooks/oracle-and-timing.md) · [cleanup](../runbooks/cleanup.md) (calendar first) · [reporting](../runbooks/reporting.md)

## Known design limits (not failures)

- The server reports only a count of conflicting meetings, not which ones.
- The invitation's Location can be empty; the app says "No location".
- Calendar reads go to the server; nothing is cached locally.
- A real accept, tentative or decline against this server had not been run before this area existed. The first run of MC-10 to MC-13 is the first real test of the app's answer request. If it fails, the card shows the error and the sync log contains "meeting response failed".

## Scenarios

### Receiving invitations

| ID | Scenario | Oracle |
|---|---|---|
| MC-01 | C invites me (single, timed): card appears in A within budget with title, date, time and zone, location or "No location", organizer, invitees with their answers, status text, three buttons | B |
| MC-02 | All-day, multi-day, recurring (daily, weekly, monthly with exceptions), and different time zone invitations render correct times and markers | B |
| MC-03 | Invitation with a Teams, Meet or Zoom link: Join shown; none: no Join; click opens through the system, not in-app (native path is area 14) | B |
| MC-04 | Invitation with required and optional attendees, many attendees (collapse and expand list), resource or room | B |
| MC-05 | Invitation with a body, attachment, Persian text, long title | B |
| MC-06 | Conflict count with an overlapping meeting; adjacent meetings | B |
| MC-07 | Invitation arrival signals (list row, notification, calendar view updating) | B |

### Answering

| ID | Scenario | Oracle |
|---|---|---|
| MC-10 | Accept: exactly one answer reaches C ("Accepted: …"), card shows Accepted, event appears in my calendar in B | C, B |
| MC-11 | Tentative: C sees "Tentative: …", calendar shows tentative | C, B |
| MC-12 | Decline: C sees "Declined: …", event not on my calendar | C, B |
| MC-13 | Change answer after answering (accept then decline) and answer again after reopening or restarting | C, B |
| MC-14 | Answer with a message or without sending a response, if Outlook offers it and the app claims it. Without a response: C receives nothing and my Sent Items gets nothing | C, B |
| MC-15 | Answer fails (offline, server error): error shown, buttons unchanged, no retry, outcome checked in Outlook before any further action | B, C |
| MC-16 | Answer a recurring meeting: this occurrence versus series, if offered | B |
| MC-17 | Answering one invitation does not affect others of the same subject | B |
| MC-18 | Sent Items copy of an answer: after Accept, Tentative and Decline, my Sent Items holds exactly one "Accepted: …" / "Tentative: …" / "Declined: …" message addressed only to the organizer (the app asks the server to save a copy). Check it in B, then in A: record how long A takes with Sent closed, then open Sent, which should show it within a few seconds (see DL-25 in area 03). The earlier run measured 1 to 3 minutes on a build that only had the periodic sync. Changing the answer later adds one new copy, not a duplicate of the first | B, A |
| MC-19 | What happens to the invitation after answering: where it sits afterwards (Inbox, Deleted Items, or stays), and whether A and B agree on that. Record the real server behavior; the mock moves it to Deleted Items and that is unverified live | B |

### Updates, cancellation and refusals

| ID | Scenario | Oracle |
|---|---|---|
| MC-20 | C changes time or location: new invitation shows the change; the old one shows "Updated invitation exists" and no buttons | B |
| MC-21 | C changes only attendees or body | B |
| MC-22 | C cancels: A shows "Canceled", old time struck through, no buttons; calendar entry gone | B |
| MC-23 | A attempts to answer a reply, a cancellation, a stale invitation and plain mail: refused, C sees nothing | C |
| MC-24 | Cancel after I accepted; update after I declined | B |
| MC-25 | Replies from C to a meeting I organized ("Accepted/Declined/Tentative"): card shows who answered and what | B |

### Organizing from the app

| ID | Scenario | Oracle |
|---|---|---|
| MC-30 | Create an event with C invited, from the calendar view, with title, time, zone, location, body, reminder, attendee types. My Sent Items holds the invitation once | C, B |
| MC-31 | C accepts, declines, proposes a new time; A shows each response and the attendee list state | B, C |
| MC-32 | Edit time, location, attendees of my meeting; C gets an update | C |
| MC-33 | Cancel my meeting; C gets a cancellation; event removed in both; my Sent Items holds the cancellation once. Same check for an update sent in MC-32 | C, B |
| MC-34 | Event without attendees (appointment), all-day event, recurring event, event with reminder | B |
| MC-35 | Delete a recurring event: occurrence versus series | B |

### Calendar views

| ID | Scenario | Oracle |
|---|---|---|
| MC-40 | Day, work week, week and month views for the invitation week: same events, times, zone, all-day band | B |
| MC-41 | Navigation: today, previous and next, jump to date, keyboard, persisted view | B |
| MC-42 | Overlapping events layout, long events spanning days, events spanning midnight, events across DST or zone changes | B |
| MC-43 | Event details popover or panel: fields match; open the related message | B |
| MC-44 | Calendar systems and week start (Persian calendar, Saturday start) | B |
| MC-45 | Multiple calendars and shared calendars, birthdays, holidays, if present | B |
| MC-46 | Calendar load time and behavior when the server is slow | measured |
| MC-47 | New invitation, update and cancellation reflected in an open calendar view without reload | B |

### Free/busy and rooms

| ID | Scenario | Oracle |
|---|---|---|
| MC-50 | Availability or suggested times when inviting, if offered | B |
| MC-51 | Room finder, if offered | B |

## Out of scope

Join link native open (14), reminders as OS notifications (14), tasks (07).
