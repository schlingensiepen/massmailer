//! End-to-end tests on the PC-Freunde-Fulda example (no network needed).

use std::fs;
use std::path::{Path, PathBuf};

use massmailer::config::Settings;
use massmailer::render::{escape_markdown, text_to_html};
use massmailer::run::{self, Mode, Options};

fn example() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/pc-freunde-fulda")
}

fn state(name: &str) -> PathBuf {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target/test-runs")
        .join(name);
    let _ = fs::remove_dir_all(&p);
    p
}

/// Run with extra settings; returns the run folder.
fn run_with(name: &str, mode: Mode, sets: &[(&str, &str)]) -> PathBuf {
    let st = state(name);
    let mut overrides: Vec<(String, String)> = sets
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    overrides.push(("run.state_dir".into(), st.to_string_lossy().into_owned()));
    let s = Settings::load(&[example().join("mailing.example.json")], &overrides).unwrap();
    run::execute(
        &s,
        &Options {
            mode,
            yes: true,
            verbose: false,
        },
    )
    .unwrap();
    fs::read_dir(&st).unwrap().next().unwrap().unwrap().path()
}

fn read(dir: &Path, f: &str) -> String {
    fs::read_to_string(dir.join("mails").join(f)).unwrap()
}

#[test]
fn markdown_in_letterhead() {
    let dir = run_with("md", Mode::Render, &[]);
    let html = read(&dir, "0001.html");
    let text = read(&dir, "0001.txt");
    let eml = read(&dir, "0001.eml");
    // values stay literal, condition works
    assert!(html.contains("Anna_Maria *Stern*"), "{html}");
    assert!(html.contains("<em>Kassenwartin</em>"));
    assert!(text.contains("Anna_Maria *Stern*"), "{text}");
    // linked stylesheet is inlined and the link removed
    assert!(!html.contains("<link"), "{html}");
    assert!(html.contains("padding: 16px 24px"), "{html}");
    // logo embedded, preheader present
    assert!(html.contains("src=\"cid:img1\""), "{html}");
    assert!(html.contains("Jahrestreffen am 14. März 2027"));
    // text frame and MIME structure
    assert!(text.starts_with("PC-Freunde-Fulda e.V.\n"), "{text}");
    assert!(eml.contains("multipart/alternative") && eml.contains("multipart/related"));
    // Content-ID unique per message in the sender's domain (RFC 2392)
    let cid = eml
        .lines()
        .find_map(|l| l.strip_prefix("Content-ID: <img1."))
        .expect("Content-ID of the logo");
    assert!(cid.ends_with('>') && cid.contains('@'), "{cid}");
    // Message-ID in the sender's domain, not the local host name
    let mid = eml
        .lines()
        .find(|l| l.starts_with("Message-ID: "))
        .expect("Message-ID header");
    assert!(mid.ends_with("@example.org>"), "{mid}");
    assert!(
        eml.contains("Einladung zum Jahrestreffen, Anna_Maria"),
        "{eml}"
    );
    // row 2: HTML in a value is escaped, two Cc from one cell
    let html2 = read(&dir, "0002.html");
    assert!(html2.contains("&lt;b&gt;Meier&lt;/b&gt;"), "{html2}");
    let eml2 = read(&dir, "0002.eml");
    assert!(eml2.contains("carla@example.org") && eml2.contains("dora@example.org"));
    assert!(dir.join("manifest.json").exists());
}

#[test]
fn text_body_without_letterhead_is_plain() {
    let tmp = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-runs/plain.txt");
    fs::create_dir_all(tmp.parent().unwrap()).unwrap();
    fs::write(
        &tmp,
        "Hallo {{ vorname }},\r\n\r\nsiehe https://example.org.\r\n",
    )
    .unwrap();
    let dir = run_with(
        "txt",
        Mode::Render,
        &[
            ("message.body", tmp.to_str().unwrap()),
            ("letterhead.dir", ""),
            ("message.preheader", ""),
        ],
    );
    let eml = read(&dir, "0001.eml");
    assert!(!eml.contains("text/html"), "{eml}");
    assert!(read(&dir, "0001.txt").contains("Hallo Anna_Maria,\n\nsiehe https://example.org."));
}

#[test]
fn redirect_rewrites_recipients() {
    let dir = run_with(
        "redirect",
        Mode::DryRun,
        &[
            ("sending.redirect_to", "test@example.net"),
            ("sending.limit", "1"),
        ],
    );
    let eml = read(&dir, "0001.eml");
    assert!(eml.contains("To: test@example.net"), "{eml}");
    assert!(!eml.contains("\r\nCc:"));
    assert!(eml.contains("TEST an anna@example.org"), "{eml}");
    assert!(!dir.join("mails/0002.eml").exists());
    assert!(
        fs::read_to_string(dir.join("log.jsonl"))
            .unwrap()
            .contains("\"dry-run\"")
    );
}

#[test]
fn helpers() {
    assert_eq!(escape_markdown("a*b_c"), "a\\*b\\_c");
    let h = text_to_html("Zeile 1\nZeile 2\n\nMail an vorstand@example.org.");
    assert!(h.contains("Zeile 1<br>\nZeile 2"));
    assert!(h.contains("<a href=\"mailto:vorstand@example.org\">vorstand@example.org</a>."));
}

#[test]
fn ses_send_without_configuration_set_is_refused() {
    let st = state("untracked");
    let load = |extra: &[(&str, &str)]| {
        let mut o: Vec<(String, String)> = vec![
            ("run.state_dir".into(), st.to_string_lossy().into_owned()),
            (
                "smtp.host".into(),
                "email-smtp.eu-central-1.amazonaws.com".into(),
            ),
            ("ses.configuration_set".into(), "".into()),
        ];
        o.extend(extra.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        Settings::load(&[example().join("mailing.example.json")], &o).unwrap()
    };
    let opt = Options {
        mode: Mode::Send,
        yes: true,
        verbose: false,
    };
    let err = run::execute(&load(&[]), &opt).unwrap_err().to_string();
    assert!(err.contains("ses.configuration_set is not set"), "{err}");
    assert!(!st.exists(), "no run folder for a refused send");
    // a dry run is not affected
    run::execute(
        &load(&[]),
        &Options {
            mode: Mode::DryRun,
            ..opt
        },
    )
    .unwrap();
}

#[test]
fn embed_and_attach_adds_separate_image_attachments() {
    let dir = run_with(
        "attach",
        Mode::Render,
        &[("message.images", "embed_and_attach")],
    );
    let eml = read(&dir, "0001.eml");
    // still embedded and referenced from the HTML
    assert!(eml.contains("multipart/related"), "{eml}");
    assert!(
        eml.contains("Content-Disposition: inline; filename=\"logo.png\""),
        "{eml}"
    );
    // and once more as a regular attachment without Content-ID, so Exchange shows it
    assert!(eml.contains("multipart/mixed"), "{eml}");
    assert!(
        eml.contains("Content-Disposition: attachment; filename=\"logo.png\""),
        "{eml}"
    );
    assert_eq!(eml.matches("Content-ID: ").count(), 1, "{eml}");
    // default: embedded only, named after its source
    let dir = run_with("attach-default", Mode::Render, &[]);
    let eml = read(&dir, "0001.eml");
    assert!(!eml.contains("Content-Disposition: attachment"), "{eml}");
    assert!(eml.contains("filename=\"logo.png\""), "{eml}");
}
