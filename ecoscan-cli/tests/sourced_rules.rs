//! Regression cases beyond the examples embedded in the native rule catalog.
use ecoscan::{
    config::ScanFilter,
    engine::{analyze_source, native::CASES},
    model::{Language, RuleSource, RuleStatus},
};
use std::path::Path;

const IDS: [&str; 5] = ["ES-HTML-01", "ES-JS-06", "ES-PY-21", "ES-PY-22", "ES-PY-23"];

#[test]
fn cli_scans_bundled_examples_with_the_default_rule_set() {
    let home = tempfile::tempdir().unwrap();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_ecoscan"))
        .env_clear()
        .env("HOME", home.path())
        .args(["scan", "tests/fixtures", "--no-history", "-f", "json"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let issues = report["issues"].as_array().unwrap();
    for id in IDS {
        assert_eq!(
            issues.iter().filter(|i| i["rule_id"] == id).count(),
            1,
            "{id}"
        );
    }
}

fn findings(lang: Language, code: &str) -> Vec<(String, usize)> {
    let filter = ScanFilter {
        include_rules: Some(IDS.map(String::from).into()),
        ..Default::default()
    };
    analyze_source(Path::new("example"), lang, code, &filter)
        .into_iter()
        .map(|i| (i.rule_id, i.line))
        .collect()
}

#[test]
fn public_references_do_not_imply_detector_approval() {
    let approved = ScanFilter {
        statuses: [RuleStatus::Approved].into(),
        include_rules: Some(IDS.map(String::from).into()),
        ..Default::default()
    };
    for id in IDS {
        let case = CASES.iter().find(|c| c.meta.id == id).unwrap();
        assert_eq!(case.meta.status, RuleStatus::InProgress);
        assert_eq!(case.meta.source, RuleSource::Custom);
        assert_eq!(case.confidence, "advisory");
        assert!(case.meta.source_ref.starts_with("https://"));
        for &lang in case.meta.languages {
            let path = Path::new("example");
            assert!(analyze_source(path, lang, case.positive, &approved).is_empty());
            let issues = analyze_source(path, lang, case.positive, &ScanFilter::default());
            let issue = issues.iter().find(|i| i.rule_id == id).unwrap();
            assert_eq!(issue.source_ref, case.meta.source_ref);
        }
    }
}

#[test]
fn only_static_font_preloads_missing_the_attribute() {
    let html = r#"<LINK HREF='x.woff2'
        AS=FONT rel='preload' data-crossorigin='false' />
<link rel="preload" as="font" href="x" CROSSORIGIN="anonymous">
<link rel="preload" as="font" href="data:font/woff2;base64,abc">
<link rel="preload" as="font">
<link rel="preload" as="image" href="x">
<link rel="stylesheet" as="font" href="x">
<script>const sample = '<link rel="preload" as="font" href="x">'</script>
<link rel="preload" as="font" href="x" :crossorigin="mode">
<link rel="preload" as="font" href="y">"#;
    assert_eq!(
        findings(Language::Html, html),
        [("ES-HTML-01".into(), 1), ("ES-HTML-01".into(), 10)]
    );
}

#[test]
fn xhr_needs_a_window_binding_and_literal_third_argument() {
    let js = r#"const x = new window.XMLHttpRequest();
// optional comment
x.open("GET", url(a,b), /* asynchronous? */ false);
const workerReq = new XMLHttpRequest(); workerReq.open('GET', url, false);
const other = new window.XMLHttpRequest(); db.open('GET', url, false);
const req = new window.XMLHttpRequest(); req.open('GET', url);
const a = new window.XMLHttpRequest(); a.open('GET', url, flag, false);
const b = new window.XMLHttpRequest(); b.open(...args, url, false);
let c = new window.XMLHttpRequest(); c = db; c.open('GET', url, false);"#;
    for lang in [Language::JavaScript, Language::TypeScript] {
        assert_eq!(findings(lang, js), [("ES-JS-06".into(), 3)]);
    }
}

#[test]
fn django_skips_cached_results_slices_and_unrelated_queries() {
    let py = r#"rows = Order.objects.all()
if rows: print(len(rows))
if Order.objects.filter(x=f(1)).exists(): pass
if not Order.objects.exclude(active=True): pass
flag = bool(Order.objects.all())
total = len(Order.objects.filter(
    active=True,
))
count = len(Order.objects.all()[:5])
if Order.objects.all().first(): pass
if items.filter(active=True): pass
if Order.objects.filter(key=x) and check(): pass
values = list(Order.objects.all())
total = len(Order.objects.all().values_list('name'))
"#;
    assert_eq!(
        findings(Language::Python, py),
        [
            ("ES-PY-22".into(), 4),
            ("ES-PY-22".into(), 5),
            ("ES-PY-21".into(), 6)
        ]
    );
}

#[test]
fn parquet_needs_a_direct_keyword_argument() {
    let py = r#"df.to_parquet(
    make_path(day), compression = None, index=False
)
df.to_parquet(path, metadata=dict(compression=None))
df.to_parquet('compression=None')
df.to_parquet(path, compression=codec)
df.to_parquet(path)
df.to_parquet(path, compression=None if debug else 'gzip')
df.to_parquet(path, # compression=None
    index=False)
"#;
    assert_eq!(findings(Language::Python, py), [("ES-PY-23".into(), 1)]);
}
