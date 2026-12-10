use mail_agent_sanitize::sanitize_mail;
use std::time::Instant;

fn build(variant: &str, n: usize) -> String {
    let open = "<div>".repeat(n);
    let close = "</div>".repeat(n);
    let hdr = "<div id=\"divRplyFwdMsg\"><p><b>From:</b> a<br><b>Sent:</b> b<br><b>To:</b> c<br><b>Subject:</b> d</p></div>";
    match variant {
        // reply text, then a header marker, inside deep wrappers (split_node recursion)
        "split" => format!("<html><body>{open}<p>my reply</p>{hdr}<p>old text</p>{close}</body></html>"),
        // leading header inside deep wrappers (strip + is_blank / trim_leading_blank recursion)
        "lead" => format!("<html><body>{open}<hr>{hdr}<p>forwarded text</p>{close}</body></html>"),
        // every nested div starts with a label-looking line (quadratic re-serialisation)
        "labels" => { let mut s = String::from("<html><body>"); for _ in 0..n { s.push_str("<div>From: a<br>"); } s.push_str("x"); s.push_str(&"</div>".repeat(n)); s.push_str("</body></html>"); s }
        // many sibling blockquotes (has_following_reply_text re-serialises siblings)
        "bq" => { let mut s = String::from("<html><body><p>reply</p>"); for _ in 0..n { s.push_str("<blockquote>q</blockquote>"); } s.push_str("</body></html>"); s }
        // many sibling header-looking divs
        "many" => { let mut s = String::from("<html><body><p>reply</p>"); for _ in 0..n { s.push_str("<div>From: a<br>Sent: b<br>To: c<br>x</div>"); } s.push_str("</body></html>"); s }
        // reply text, then deep inline nesting around a text quote marker (recursion in split_node, no slow block path)
        "deepb" => format!("<html><body><p>my reply</p>{}<p>-----Original Message-----</p><p>From: a<br>Sent: b<br>To: c<br>Subject: d</p><p>old</p>{}</body></html>", "<b>".repeat(n), "</b>".repeat(n)),
        "deepb_lead" => format!("<html><body>{}<hr><div id=\"divRplyFwdMsg\"><p>From: a<br>Sent: b<br>To: c<br>Subject: d</p></div>{}<p>text</p></body></html>", "<span>".repeat(n), "</span>".repeat(n)),
        _ => unreachable!(),
    }
}

#[test]
fn poc() {
    let variant = std::env::var("V").unwrap();
    let n: usize = std::env::var("N").unwrap().parse().unwrap();
    let stack: usize = std::env::var("STACK_KB").map(|v| v.parse().unwrap()).unwrap_or(2048) * 1024;
    let html = build(&variant, n);
    let size = html.len();
    let handle = std::thread::Builder::new().stack_size(stack).spawn(move || {
        let t = Instant::now();
        let p = sanitize_mail(&html, None);
        (t.elapsed(), p.unique_text.len())
    }).unwrap();
    let (elapsed, len) = handle.join().unwrap();
    println!("POC variant={variant} n={n} bytes={size} elapsed={elapsed:?} unique_len={len}");
}
