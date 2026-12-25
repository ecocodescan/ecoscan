use ecoscan::config::ScanFilter;
use ecoscan::engine::analyze_source;
use ecoscan::model::{Language, RuleStatus, Severity};
use ecoscan::registry;
use ecoscan::scanner::{run_scan, ScanOptions};
use std::collections::HashSet;
use std::path::Path;
use std::process::Command;
use tempfile::TempDir;

fn has_rule(issues: &[ecoscan::model::Issue], rule_id: &str) -> bool {
    issues.iter().any(|i| i.rule_id == rule_id)
}

#[test]
fn registry_covers_approved_in_progress_and_open_pr() {
    let rules = registry::all_rules();
    assert!(rules.iter().any(|r| r.status == RuleStatus::Approved));
    assert!(rules.iter().any(|r| r.status == RuleStatus::InProgress));
    assert!(rules.iter().any(|r| r.status == RuleStatus::OpenPr));

    for &lang in Language::ALL {
        let count = rules.iter().filter(|r| r.languages.contains(&lang)).count();
        assert!(count > 0, "Expected rules for language {lang}");
    }
}

#[test]
fn java_approved_in_progress_and_open_pr_rules() {
    let src = r#"
import java.io.*;
import java.sql.*;
import java.util.*;
import java.util.regex.Pattern;
import com.fasterxml.jackson.databind.ObjectMapper;
import android.location.*;

@Entity
class Author {
    @OneToMany(mappedBy = "author", fetch = FetchType.EAGER)
    private List<Book> books;
}

interface AuthorRepository extends JpaRepository<Author, Long> {
    List<Author> findAllByName(String name);
}

public class BadJava {
    private static final List<String> CACHE = new ArrayList<>();

    void work(List<Integer> ids, Connection conn, String user) throws Exception {
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < ids.size(); i++) {
            sb.append(i);
            authorRepository.findById(ids.get(i));
            Statement stmt = conn.createStatement();
            ResultSet rs = stmt.executeQuery("SELECT * FROM users");
            restTemplate.getForObject("https://api.example.com/" + i, String.class);
        }
        Pattern p = Pattern.compile("abc");
        ObjectMapper mapper = new ObjectMapper();
        LOGGER.info(String.format("User %s", user));
        Optional.of("a").orElse(expensiveDefault());
        Cookie c = new Cookie("id", "123");
        String svg = "<svg><metadata></metadata></svg>";
        String img = "banner.png";
        FileInputStream fis = new FileInputStream("a.txt");
    }
}
"#;
    let issues = analyze_source(
        Path::new("BadJava.java"),
        Language::Java,
        src,
        &ScanFilter::default(),
    );
    for expected in [
        "GCI1",
        "GCI3",
        "GCI5",
        "GCI32",
        "GCI72",
        "GCI74",
        "GCI76",
        "GCI77",
        "GCI79",
        "GCI94",
        "GCI203",
        "GCI517",
        "GCI604",
        "GCI605",
        "GCI606",
        "GCI10-JAVA",
        "S6904",
        "CRJVM206",
        "CRJVM207",
        "CRJVM-INDEX",
    ] {
        assert!(
            has_rule(&issues, expected),
            "Missing Java rule {expected} in {issues:#?}"
        );
    }
}

#[test]
fn java_compliant_code_has_no_false_positives() {
    let src = r#"
import java.io.*;
import java.sql.*;
import java.util.*;
import java.util.regex.Pattern;
import com.fasterxml.jackson.databind.ObjectMapper;

public class CleanJava {
    private static final Pattern PAT = Pattern.compile("abc");
    private static final ObjectMapper MAPPER = new ObjectMapper();

    void work(List<Integer> ids, Connection conn, String user) throws Exception {
        // String q = "SELECT * FROM ignored_in_comment";
        final int size = ids.size();
        StringBuilder sb = new StringBuilder(size);
        for (int i = 0; i < size; i++) {
            sb.append(i);
        }
        try (PreparedStatement ps = conn.prepareStatement("SELECT id, name FROM users LIMIT 10")) {
            ResultSet rs = ps.executeQuery();
            while (rs.next()) {
                LOGGER.info("User {} {}", rs.getInt("id"), rs.getString("name"));
            }
        }
        Optional<String> opt = Optional.ofNullable(user);
        String val = opt.orElseGet(() -> "fallback");
        Cookie c = new Cookie("id", val);
        c.setMaxAge(3600);
    }
}
"#;
    let issues = analyze_source(
        Path::new("CleanJava.java"),
        Language::Java,
        src,
        &ScanFilter::default(),
    );
    assert!(
        issues.is_empty(),
        "Expected 0 issues on compliant Java, got: {issues:#?}"
    );
}

#[test]
fn python_rules_including_open_pr_gci620() {
    let src = r#"
from math import *
from dataclasses import dataclass
from functools import cache
import logging
import math
import pandas as pd
import torch
import torch.nn as nn
from sklearn.ensemble import RandomForestClassifier

global_cfg = "prod"

@dataclass
class UserCfg:
    name: str

@cache
def load_item(x):
    return x

def process(data, my_dict):
    df = pd.read_csv("events.csv")
    q = "SELECT * FROM events"
    logging.debug(f"processing {global_cfg}")
    vals = []
    for k, v in my_dict.items():
        print(k)
    for i in range(len(data)):
        n = len(data)
        vals.append(math.sqrt(data[i]))
    for x in [y for y in range(100)]:
        sq = x ** 2
    model.eval()
    out = model(torch.tensor(np.random.rand(4, 4)))
    seq = nn.Sequential(
        nn.Conv2d(3, 16, 3, bias=True),
        nn.BatchNorm2d(16),
    )
    rf = RandomForestClassifier()
    arr = [1, 2]
    arr.insert(0, 9)
    try:
        v = my_dict["missing"]
    except KeyError:
        v = None
    return out, seq, rf, vals, df, q, sq, v
"#;
    let issues = analyze_source(
        Path::new("bad.py"),
        Language::Python,
        src,
        &ScanFilter::default(),
    );
    for expected in [
        "GCI4", "GCI74", "GCI89", "GCI96", "GCI97", "GCI99", "GCI100", "GCI101", "GCI103",
        "GCI104", "GCI106", "GCI108", "GCI109", "GCI110", "GCI111", "GCI112", "GCI113", "GCI114",
        "GCI404", "GCI620",
    ] {
        assert!(
            has_rule(&issues, expected),
            "Missing Python rule {expected} in {issues:#?}"
        );
    }
}

#[test]
fn js_ts_angular_and_package_json_rules() {
    let ts_src = r#"
import _ from "lodash";
import numbro from "numbro";

@Component({
  selector: 'app-items',
  templateUrl: './items.html',
})
export class ItemsComponent {
  @Get()
  public findAll(): Promise<string[]> { return Promise.resolve([]); }
}

function render() {
  const w = document.getElementById("box").clientWidth;
  const h = document.getElementById("box").clientHeight;
  const el = document.getElementById("panel");
  el.style.color = "red";
  el.style.width = "100px";
  setInterval(() => fetch("/api"), 5000);
  const q = "SELECT * FROM orders";
  return <><img src="" /><video src="a.mp4" autoPlay /></>;
}
"#;
    let ts_issues = analyze_source(
        Path::new("app.tsx"),
        Language::TypeScript,
        ts_src,
        &ScanFilter::default(),
    );
    for expected in [
        "GCI9",
        "GCI11",
        "GCI12",
        "GCI13",
        "GCI25",
        "GCI36",
        "GCI74",
        "GCI535",
        "GCI536",
        "GCI536-ANGULAR",
    ] {
        assert!(
            has_rule(&ts_issues, expected),
            "Missing TS rule {expected} in {ts_issues:#?}"
        );
    }

    let pkg = r#"{
  "name": "web-app",
  "browserslist": ["defaults"]
}"#;
    let pkg_issues = analyze_source(
        Path::new("package.json"),
        Language::JavaScript,
        pkg,
        &ScanFilter::default(),
    );
    assert!(
        has_rule(&pkg_issues, "GCI2536"),
        "Missing GCI2536 on package.json"
    );
}

#[test]
fn csharp_php_swift_kotlin_xml_k8s_and_rust_rules() {
    let cs_src = r#"
public struct Point { public int X; public double Y; }
public class Worker {
    public async void Run() {
        using var ms = new MemoryStream();
        string s = "";
        if (s == "") Console.WriteLine(Letter.A.ToString());
        var u = obj as User;
        if (u != null) { u.Ping(); }
        GC.Collect();
        var q = items.OrderBy(x => x).Where(x => x > 0).ToList();
        var f = arr.First();
    }
}
"#;
    let cs_issues = analyze_source(
        Path::new("Worker.cs"),
        Language::CSharp,
        cs_src,
        &ScanFilter::default(),
    );
    for expected in [
        "GCI81", "GCI83", "GCI84", "GCI85", "GCI86", "GCI87", "GCI88", "GCI91", "GCI92", "GCI95-CS",
    ] {
        assert!(has_rule(&cs_issues, expected), "Missing C# rule {expected}");
    }

    let php_src = r#"<?php
function run($arr) {
    global $cfg;
    for ($i = 0; $i < count($arr); $i++) {
        $res = mysqli_query($conn, "SELECT * FROM users");
    }
}
"#;
    let php_issues = analyze_source(
        Path::new("run.php"),
        Language::Php,
        php_src,
        &ScanFilter::default(),
    );
    for expected in ["GCI3", "GCI4", "GCI67", "GCI72", "GCI74"] {
        assert!(
            has_rule(&php_issues, expected),
            "Missing PHP rule {expected}"
        );
    }

    let swift_src = r#"
import UIKit
import AVFoundation
class ViewController {
    func run() {
        UIApplication.shared.isIdleTimerDisabled = true
        let gen = UIImpactFeedbackGenerator(style: .heavy)
        let session = AVCaptureSession()
        session.startRunning()
        let _ = Timer.scheduledTimer(withTimeInterval: 1.0, repeats: true) { _ in }
        UIView.animate(withDuration: 0.3) {}
    }
}
"#;
    let swift_issues = analyze_source(
        Path::new("VC.swift"),
        Language::Swift,
        swift_src,
        &ScanFilter::default(),
    );
    for expected in ["GCI505", "GCI509", "GCI512-SWIFT", "GCI528-SWIFT", "GCI603"] {
        assert!(
            has_rule(&swift_issues, expected),
            "Missing Swift rule {expected}"
        );
    }

    let kt_src = r#"
fun fetchUsers() {
    val sql = "SELECT * FROM users"
}
"#;
    let kt_issues = analyze_source(
        Path::new("Repo.kt"),
        Language::Kotlin,
        kt_src,
        &ScanFilter::default(),
    );
    assert!(
        has_rule(&kt_issues, "GCI74"),
        "Missing Kotlin PR #374 GCI74"
    );

    let xml_src = r#"
<manifest xmlns:android="http://schemas.android.com/apk/res/android">
    <uses-permission android:name="android.permission.WAKE_LOCK" />
    <application android:hardwareAccelerated="true" android:theme="@android:style/Theme.Holo.Light">
        <receiver android:name=".BootReceiver">
            <intent-filter>
                <action android:name="android.intent.action.BOOT_COMPLETED" />
            </intent-filter>
        </receiver>
    </application>
</manifest>
"#;
    let xml_issues = analyze_source(
        Path::new("AndroidManifest.xml"),
        Language::Xml,
        xml_src,
        &ScanFilter::default(),
    );
    for expected in ["GCI540", "GCI542", "GCI545", "GCI546", "GCI548", "GCI549"] {
        assert!(
            has_rule(&xml_issues, expected),
            "Missing XML rule {expected}"
        );
    }

    let k8s_src = r#"
apiVersion: apps/v1
kind: Deployment
metadata:
  name: api
spec:
  template:
    spec:
      containers:
        - name: web
          image: nginx:latest
"#;
    let k8s_issues = analyze_source(
        Path::new("deploy.yaml"),
        Language::Kubernetes,
        k8s_src,
        &ScanFilter::default(),
    );
    assert!(
        has_rule(&k8s_issues, "GCI1024"),
        "Missing Kubernetes PR #398 GCI1024"
    );

    let rs_src = r#"
fn bad_rust(items: &[i32]) {
    let mut x = 10;
    let sql = "SELECT * FROM accounts";
    if sql.contains(",") {
        println!("{}", x);
    }
}
"#;
    let rs_issues = analyze_source(
        Path::new("sample.rs"),
        Language::Rust,
        rs_src,
        &ScanFilter::default(),
    );
    for expected in ["GCI66", "GCI74", "GCI82"] {
        assert!(
            has_rule(&rs_issues, expected),
            "Missing Rust rule {expected} in {rs_issues:#?}"
        );
    }

    let html_src = r#"
<html>
<head><link rel="stylesheet" href="app.css"></head>
<body>
  <img src="" />
  <img src="hero.jpg" width="800" height="600" />
  <video src="intro.mp4" autoplay></video>
  <script src="https://platform.twitter.com/widgets.js"></script>
</body>
</html>
"#;
    let html_issues = analyze_source(
        Path::new("index.html"),
        Language::Html,
        html_src,
        &ScanFilter::default(),
    );
    for expected in [
        "GCI25",
        "GCI30",
        "GCI31",
        "GCI36",
        "GCI-WEB-IMG-RESIZE",
        "GCI-WEB-SOCIAL",
    ] {
        assert!(
            has_rule(&html_issues, expected),
            "Missing HTML rule {expected} in {html_issues:#?}"
        );
    }

    let css_src = r#"
.card {
  margin-top: 10px;
  margin-right: 10px;
  margin-bottom: 10px;
  margin-left: 10px;
  animation: spin 2s infinite;
  background-image: url("bg.png");
}
.a { color: red; font-size: 14px; }
.b { color: red; font-size: 14px; }
"#;
    let css_issues = analyze_source(
        Path::new("app.css"),
        Language::Css,
        css_src,
        &ScanFilter::default(),
    );
    for expected in ["GCI26", "GCI29", "GCI31", "GCI-WEB-CSS-GROUP"] {
        assert!(
            has_rule(&css_issues, expected),
            "Missing CSS rule {expected} in {css_issues:#?}"
        );
    }
}

#[test]
fn suppression_and_status_filtering_work() {
    let src = r#"
public class Suppressed {
    String a = "SELECT * FROM users"; // ecoscan-ignore GCI74
    // ecoscan-ignore
    String b = "SELECT * FROM orders";
}
"#;
    let issues = analyze_source(
        Path::new("Suppressed.java"),
        Language::Java,
        src,
        &ScanFilter::default(),
    );
    assert!(!has_rule(&issues, "GCI74"));

    // Filter to Approved only -> OpenPr rules like GCI606 must not run
    let mut approved_only = ScanFilter::default();
    let mut st = HashSet::new();
    st.insert(RuleStatus::Approved);
    approved_only.statuses = st;
    approved_only.min_severity = Severity::Info;

    let pr_src = r#"
class Svc {
    void f(List<Long> ids) {
        for (Long id : ids) {
            restTemplate.getForObject("https://x/" + id, String.class);
        }
    }
}
"#;
    let approved_issues = analyze_source(
        Path::new("Svc.java"),
        Language::Java,
        pr_src,
        &approved_only,
    );
    assert!(!has_rule(&approved_issues, "GCI606"));

    let all_issues = analyze_source(
        Path::new("Svc.java"),
        Language::Java,
        pr_src,
        &ScanFilter::default(),
    );
    assert!(has_rule(&all_issues, "GCI606"));
}

#[test]
fn cli_binary_runs_scan_rules_explain_and_sarif() {
    let dir = TempDir::new().unwrap();
    std::fs::write(
        dir.path().join("deploy.yaml"),
        "apiVersion: apps/v1\nkind: Deployment\nspec:\n  template:\n    spec:\n      containers:\n        - name: app\n          image: app:1\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("query.py"), "q = \"SELECT * FROM items\"\n").unwrap();

    let report = run_scan(&ScanOptions {
        root: dir.path().to_path_buf(),
        filter: ScanFilter::default(),
        exclude_globs: Vec::new(),
        respect_ignore: true,
        threads: Some(2),
    })
    .unwrap();
    assert_eq!(report.files_scanned, 2);
    assert!(has_rule(&report.issues, "GCI1024"));
    assert!(has_rule(&report.issues, "GCI74"));

    let bin = env!("CARGO_BIN_EXE_ecoscan");
    let out = Command::new(bin)
        .args([
            "scan",
            dir.path().to_str().unwrap(),
            "--format",
            "sarif",
            "--no-history",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("\"version\": \"2.1.0\""));
    assert!(stdout.contains("GCI1024"));

    let explain = Command::new(bin)
        .args(["explain", "GCI606"])
        .output()
        .unwrap();
    assert!(explain.status.success());
    assert!(String::from_utf8_lossy(&explain.stdout).contains("Avoid HTTP calls inside loops"));
}

#[test]
fn self_scan_src_has_zero_issues() {
    let report = run_scan(&ScanOptions {
        root: Path::new("src").to_path_buf(),
        filter: ScanFilter::default(),
        exclude_globs: Vec::new(),
        respect_ignore: true,
        threads: Some(2),
    })
    .unwrap();
    assert!(
        report.issues.is_empty(),
        "Expected Ecoscan's own src/ to be clean, found: {:#?}",
        report.issues
    );
}

#[test]
fn cli_bare_version_help_and_table_output_contract() {
    let bin = env!("CARGO_BIN_EXE_ecoscan");

    // 1. Bare `ecoscan` explains tool purpose & usage instead of scanning
    let bare = Command::new(bin).output().unwrap();
    assert!(bare.status.success());
    let bare_out = String::from_utf8_lossy(&bare.stdout);
    assert!(bare_out.contains("ecoCode Rules Engine v0.0.1"));
    assert!(bare_out.contains("What it is:"));
    assert!(bare_out.contains("How to use:"));
    assert!(bare_out.contains("ecoscan scan"));

    // 2. `-v` and `--version` show 0.0.1 & ecoCode
    for flag in ["-v", "--version"] {
        let v = Command::new(bin).arg(flag).output().unwrap();
        assert!(v.status.success());
        let v_out = String::from_utf8_lossy(&v.stdout);
        assert!(v_out.contains("0.0.1"));
        assert!(v_out.contains("ecoCode"));
    }

    // 3. `-h` / `--help` show flags cleanly
    let help = Command::new(bin).arg("-h").output().unwrap();
    assert!(help.status.success());
    let h_out = String::from_utf8_lossy(&help.stdout);
    assert!(h_out.contains("--ignore"));
    assert!(h_out.contains("--rule"));
    assert!(h_out.contains("--html"));
    assert!(h_out.contains("scan"));

    // 4. `ecoscan scan tests/fixtures` renders ecoCode banner + required table columns
    let scan = Command::new(bin)
        .args(["scan", "tests/fixtures", "--no-color", "--no-history"])
        .output()
        .unwrap();
    assert!(scan.status.success());
    let s_out = String::from_utf8_lossy(&scan.stdout);
    assert!(s_out.contains("ecoCode v0.0.1"));
    for col in [
        "Rule ID",
        "Rule Name",
        "Issue Type",
        "Suggested Fix",
        "File Name",
        "Row",
        "Col",
    ] {
        assert!(s_out.contains(col), "Missing column header '{col}'");
    }
    assert!(s_out.contains("CAST-06"));
    assert!(s_out.contains("GMT-01"));
    assert!(s_out.contains("GMT-03"));
    assert!(s_out.contains("GWF-02"));
}

#[test]
fn cli_ignore_custom_rules_and_html_report() {
    let bin = env!("CARGO_BIN_EXE_ecoscan");
    let tmp = TempDir::new().unwrap();
    let sub = tmp.path().join("ignored_dir");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(sub.join("bad.sql"), "SELECT * FROM users;\n").unwrap();
    std::fs::write(
        tmp.path().join("app.py"),
        "import time\nprint('hello')\ntime.sleep(0.05)\n",
    )
    .unwrap();

    // Ignore folder `ignored_dir` and rule `GMT-03` + define custom inline rule and export --html
    let html_path = tmp.path().join("out/ecoscan-report.html");
    let out = Command::new(bin)
        .args([
            "scan",
            tmp.path().to_str().unwrap(),
            "-i",
            "ignored_dir,GMT-03",
            "-r",
            "CUSTOM-PRINT|Avoid stdout print in production|python|minor|print\\(|Use structured logging",
            "--html",
            html_path.to_str().unwrap(),
            "--format",
            "json",
            "--no-history",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let report: ecoscan::model::ScanReport = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report.version, "0.0.1");
    assert_eq!(report.files_scanned, 1); // ignored_dir skipped
    assert!(has_rule(&report.issues, "CUSTOM-PRINT"));
    assert!(!has_rule(&report.issues, "GMT-03"));
    assert!(!has_rule(&report.issues, "GCI74"));

    // HTML report generated and contains escaped content + ecoCode version + custom rule
    let html = std::fs::read_to_string(&html_path).unwrap();
    assert!(html.contains("ecoCode Engine v0.0.1"));
    assert!(html.contains("CUSTOM-PRINT"));
    assert!(html.contains("Use structured logging"));

    // Also test loading external TOML custom rules file (`rules/custom-rules.example.toml`)
    let toml_out = Command::new(bin)
        .args([
            "scan",
            tmp.path().to_str().unwrap(),
            "-i",
            "ignored_dir",
            "-r",
            "rules/custom-rules.example.toml",
            "--source",
            "custom",
            "--format",
            "json",
            "--no-history",
        ])
        .output()
        .unwrap();
    assert!(toml_out.status.success());
    let toml_report: ecoscan::model::ScanReport = serde_json::from_slice(&toml_out.stdout).unwrap();
    assert!(has_rule(&toml_report.issues, "ORG-GREEN-001"));

    // Test top-level `ecoscan --html <file>` in tmp working directory
    let top_html = tmp.path().join("top-report.html");
    let top_run = Command::new(bin)
        .current_dir(tmp.path())
        .args([
            "--html",
            top_html.to_str().unwrap(),
            "-i",
            "ignored_dir",
            "--no-history",
        ])
        .output()
        .unwrap();
    assert!(top_run.status.success());
    assert!(top_html.exists());
}

#[test]
fn cli_sqlite_scan_history_stats_and_diff() {
    let bin = env!("CARGO_BIN_EXE_ecoscan");
    let tmp = TempDir::new().unwrap();
    let db_path = tmp.path().join("db/history.db");
    let proj_dir = tmp.path().join("my-service");
    std::fs::create_dir_all(&proj_dir).unwrap();

    // Scan 1: Python file with two issues (GCI74 + GMT-03)
    let py_file = proj_dir.join("worker.py");
    std::fs::write(
        &py_file,
        "import time\nfor x in [1, 2]:\n    time.sleep(0.05)\nq = \"SELECT * FROM jobs\"\n",
    )
    .unwrap();

    let s1 = Command::new(bin)
        .args([
            "scan",
            proj_dir.to_str().unwrap(),
            "--db",
            db_path.to_str().unwrap(),
            "--no-color",
        ])
        .output()
        .unwrap();
    assert!(
        s1.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&s1.stderr)
    );
    let s1_out = String::from_utf8_lossy(&s1.stdout);
    assert!(s1_out.contains("Scan #1 saved to SQLite"));
    assert!(db_path.exists());

    // Scan 2: Fix GMT-03 sleep, add SQL file with CAST-06
    std::fs::write(&py_file, "q = \"SELECT * FROM jobs\"\n").unwrap();
    std::fs::write(
        proj_dir.join("cleanup.sql"),
        "UPDATE sessions SET expired = 1;\n",
    )
    .unwrap();

    let s2 = Command::new(bin)
        .args([
            "scan",
            proj_dir.to_str().unwrap(),
            "--db",
            db_path.to_str().unwrap(),
            "--no-color",
        ])
        .output()
        .unwrap();
    assert!(s2.status.success());
    let s2_out = String::from_utf8_lossy(&s2.stdout);
    assert!(s2_out.contains("Scan #2 saved to SQLite"));

    // Query `ecoscan history -f json`
    let hist = Command::new(bin)
        .args(["history", "--db", db_path.to_str().unwrap(), "-f", "json"])
        .output()
        .unwrap();
    assert!(hist.status.success());
    let rows: Vec<ecoscan::storage::ScanSummaryRow> = serde_json::from_slice(&hist.stdout).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].id, 2);
    assert_eq!(rows[1].id, 1);

    // An exact numeric ID must beat a newer scan whose random UUID shares the prefix.
    rusqlite::Connection::open(&db_path)
        .unwrap()
        .execute(
            "UPDATE scans SET scan_uuid='12345678-0000-4000-8000-000000000000' WHERE id=2",
            [],
        )
        .unwrap();

    // Replay Scan #1 from SQLite (`--show 1`) without re-scanning workspace
    let replay = Command::new(bin)
        .args([
            "history",
            "--db",
            db_path.to_str().unwrap(),
            "--show",
            "1",
            "--no-color",
        ])
        .output()
        .unwrap();
    assert!(replay.status.success());
    assert!(String::from_utf8_lossy(&replay.stdout).contains("GMT-03"));

    // Query `ecoscan stats -f json`
    let stats_cmd = Command::new(bin)
        .args(["stats", "--db", db_path.to_str().unwrap(), "-f", "json"])
        .output()
        .unwrap();
    assert!(stats_cmd.status.success());
    let stats: ecoscan::storage::HistoryStats = serde_json::from_slice(&stats_cmd.stdout).unwrap();
    assert_eq!(stats.total_scans, 2);
    assert_eq!(stats.projects_tracked, 1);
    assert!(!stats.top_rules.is_empty());

    // Query `ecoscan diff -f json`
    let diff_cmd = Command::new(bin)
        .args(["diff", "--db", db_path.to_str().unwrap(), "-f", "json"])
        .output()
        .unwrap();
    assert!(diff_cmd.status.success());
    let diff: ecoscan::storage::ScanDiff = serde_json::from_slice(&diff_cmd.stdout).unwrap();
    assert_eq!(diff.base_scan.id, 1);
    assert_eq!(diff.head_scan.id, 2);
    assert!(diff.resolved_findings.iter().any(|f| f.rule_id == "GMT-03"));
    assert!(diff.new_findings.iter().any(|f| f.rule_id == "CAST-06"));
    assert_eq!(diff.persistent_count, 2); // GCI74 + CAST-06 in worker.py stayed across scans

    // Prune keeping latest 1 scan
    let prune = Command::new(bin)
        .args([
            "history",
            "--db",
            db_path.to_str().unwrap(),
            "--clear",
            "--keep",
            "1",
        ])
        .output()
        .unwrap();
    assert!(prune.status.success());
    assert!(String::from_utf8_lossy(&prune.stdout).contains("Cleared 1 scan"));
}

#[test]
fn cli_estimate_models_cloud_onprem_dvfs_and_savings() {
    let bin = env!("CARGO_BIN_EXE_ecoscan");

    // 1. Estimate on fixtures with company on-prem profile (JSON)
    let onprem = Command::new(bin)
        .args([
            "estimate",
            "tests/fixtures",
            "--profile",
            "onprem",
            "-f",
            "json",
        ])
        .output()
        .unwrap();
    assert!(onprem.status.success());
    let onprem_est: ecoscan::carbon::CarbonEstimateReport =
        serde_json::from_slice(&onprem.stdout).unwrap();
    assert_eq!(onprem_est.profile.pue, 1.52);
    assert!(onprem_est.idle_facility_watts > 0.0);
    assert!(onprem_est.utilization_curve.len() == 6);
    assert!(onprem_est.co2_saved_kg_year > 0.0);

    // 2. Compare clean Sweden grid (aws-eu-north-1) vs India grid (aws-ap-south-1)
    let sweden = Command::new(bin)
        .args([
            "estimate",
            "tests/fixtures",
            "--profile",
            "aws-eu-north-1",
            "-f",
            "json",
        ])
        .output()
        .unwrap();
    let india = Command::new(bin)
        .args([
            "estimate",
            "tests/fixtures",
            "--profile",
            "aws-ap-south-1",
            "-f",
            "json",
        ])
        .output()
        .unwrap();
    assert!(sweden.status.success());
    assert!(india.status.success());
    let sweden_est: ecoscan::carbon::CarbonEstimateReport =
        serde_json::from_slice(&sweden.stdout).unwrap();
    let india_est: ecoscan::carbon::CarbonEstimateReport =
        serde_json::from_slice(&india.stdout).unwrap();
    assert!(
        sweden_est.baseline_operational_co2_kg_year < india_est.baseline_operational_co2_kg_year
    );

    // 3. `scan --carbon --db` saves carbon estimates into SQLite
    let tmp = TempDir::new().unwrap();
    let db_path = tmp.path().join("carbon-history.db");
    let scan_carbon = Command::new(bin)
        .args([
            "scan",
            "tests/fixtures",
            "--carbon",
            "--profile",
            "aws-eu-west-3",
            "--db",
            db_path.to_str().unwrap(),
            "--no-color",
        ])
        .output()
        .unwrap();
    assert!(scan_carbon.status.success());
    let scan_out = String::from_utf8_lossy(&scan_carbon.stdout);
    assert!(scan_out.contains("Ecoscan Energy, CO2 & SCI Model"));
    assert!(scan_out.contains("aws-eu-west-3"));

    let hist = Command::new(bin)
        .args(["history", "--db", db_path.to_str().unwrap(), "-f", "json"])
        .output()
        .unwrap();
    assert!(hist.status.success());
    let rows: Vec<ecoscan::storage::ScanSummaryRow> = serde_json::from_slice(&hist.stdout).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].cloud_profile.as_deref(), Some("aws-eu-west-3"));
    assert!(rows[0].est_co2_kg_year.unwrap_or(0.0) > 0.0);
    assert!(rows[0].sci_g_per_1k_req.unwrap_or(0.0) > 0.0);
}

fn git_cmd(repo: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(repo)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn cli_git_diff_staged_and_since_scanning() {
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path();
    git_cmd(repo, &["init"]);
    git_cmd(repo, &["config", "user.email", "eco@example.com"]);
    git_cmd(repo, &["config", "user.name", "EcoBot"]);

    std::fs::write(
        repo.join("clean.py"),
        "def add(a: int, b: int) -> int:\n    return a + b\n",
    )
    .unwrap();
    std::fs::write(repo.join("base_bad.py"), "q = \"SELECT * FROM old_logs\"\n").unwrap();
    git_cmd(repo, &["add", "."]);
    git_cmd(repo, &["commit", "-m", "initial commit"]);

    std::fs::write(
        repo.join("head_bad.py"),
        "def run():\n    q = \"SELECT * FROM users\"\n    return q\n",
    )
    .unwrap();
    git_cmd(repo, &["add", "head_bad.py"]);
    git_cmd(repo, &["commit", "-m", "add head_bad.py"]);

    let bin = env!("CARGO_BIN_EXE_ecoscan");
    let since_out = Command::new(bin)
        .args([
            "scan",
            repo.to_str().unwrap(),
            "--since",
            "HEAD~1",
            "-f",
            "json",
            "--no-history",
        ])
        .output()
        .unwrap();
    assert!(since_out.status.success());
    let since_env: ecoscan::telemetry::EnrichedScanEnvelope =
        serde_json::from_slice(&since_out.stdout).unwrap();
    assert_eq!(since_env.report.files_scanned, 1);
    assert!(has_rule(&since_env.report.issues, "GCI74"));
    assert!(since_env
        .report
        .issues
        .iter()
        .all(|i| i.file.ends_with("head_bad.py")));

    // Stage an HTML file with eco issues and scan --staged only
    std::fs::write(
        repo.join("staged.html"),
        "<img src=\"hero.png\">\n<link href=\"https://fonts.googleapis.com/css2?family=Inter\" rel=\"stylesheet\">\n",
    )
    .unwrap();
    git_cmd(repo, &["add", "staged.html"]);

    let staged_out = Command::new(bin)
        .args([
            "scan",
            repo.to_str().unwrap(),
            "--staged",
            "-f",
            "json",
            "--no-history",
        ])
        .output()
        .unwrap();
    assert!(staged_out.status.success());
    let staged_env: ecoscan::telemetry::EnrichedScanEnvelope =
        serde_json::from_slice(&staged_out.stdout).unwrap();
    assert_eq!(staged_env.report.files_scanned, 1);
    assert!(has_rule(&staged_env.report.issues, "GSF-02"));
    assert!(staged_env
        .report
        .issues
        .iter()
        .all(|i| i.file.ends_with("staged.html")));
}

#[test]
fn cli_quality_gate_severity_rule_slo_and_regression() {
    let tmp = TempDir::new().unwrap();
    let app_dir = tmp.path().join("svc");
    std::fs::create_dir_all(&app_dir).unwrap();
    let sql_path = app_dir.join("query.sql");
    std::fs::write(&sql_path, "SELECT * FROM users;\n").unwrap();

    let bin = env!("CARGO_BIN_EXE_ecoscan");
    let baseline_path = tmp.path().join("baseline.json");

    // 1. Failing --max-rule gate returns exit code 1
    let fail_rule = Command::new(bin)
        .args([
            "scan",
            app_dir.to_str().unwrap(),
            "--max-rule",
            "CAST-06=0",
            "--no-history",
        ])
        .output()
        .unwrap();
    assert_eq!(fail_rule.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&fail_rule.stdout).contains("Quality Gate"));

    // 2. Failing --max-high (Major) or --min-score returns exit code 1
    let fail_slo = Command::new(bin)
        .args([
            "scan",
            app_dir.to_str().unwrap(),
            "--max-high",
            "0",
            "--min-score",
            "99.5",
            "--no-history",
        ])
        .output()
        .unwrap();
    assert_eq!(fail_slo.status.code(), Some(1));

    // 3. Save baseline JSON then re-scan unchanged -> regression gate passes
    let save_base = Command::new(bin)
        .args([
            "scan",
            app_dir.to_str().unwrap(),
            "--save-baseline",
            baseline_path.to_str().unwrap(),
            "--baseline",
            baseline_path.to_str().unwrap(),
            "--fail-on-regression",
            "--no-history",
        ])
        .output()
        .unwrap();
    assert!(save_base.status.success());

    // 4. Introduce a second violation -> regression gate fails exit code 1
    std::fs::write(&sql_path, "SELECT * FROM users;\nSELECT * FROM orders;\n").unwrap();
    let regress = Command::new(bin)
        .args([
            "scan",
            app_dir.to_str().unwrap(),
            "--baseline",
            baseline_path.to_str().unwrap(),
            "--fail-on-regression",
            "--no-history",
        ])
        .output()
        .unwrap();
    assert_eq!(regress.status.code(), Some(1));
}

#[test]
fn cli_fix_dry_run_and_apply_plus_completions() {
    let tmp = TempDir::new().unwrap();
    let html = tmp.path().join("index.html");
    let original = "<img src=\"banner.png\">\n<link href=\"https://fonts.googleapis.com/css2?family=Inter\" rel=\"stylesheet\">\n";
    std::fs::write(&html, original).unwrap();

    let bin = env!("CARGO_BIN_EXE_ecoscan");

    // 1. Dry-run previews fixes without mutating disk
    let dry = Command::new(bin)
        .args(["fix", "--dry-run", tmp.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert!(dry.status.success());
    assert!(String::from_utf8_lossy(&dry.stdout).contains("DRY RUN"));
    assert_eq!(std::fs::read_to_string(&html).unwrap(), original);

    // 2. Apply fixes updates disk safely
    let applied = Command::new(bin)
        .args(["fix", tmp.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert!(applied.status.success());
    let updated = std::fs::read_to_string(&html).unwrap();
    assert!(updated.contains("loading=\"lazy\""));
    assert!(updated.contains("display=swap"));

    // 3. Re-running scan sees neither GSF-02 nor RGESN-4.8 anymore
    let post_scan = run_scan(&ScanOptions {
        root: tmp.path().to_path_buf(),
        filter: ScanFilter::default(),
        exclude_globs: Vec::new(),
        respect_ignore: true,
        threads: Some(2),
    })
    .unwrap();
    assert!(!has_rule(&post_scan.issues, "GSF-02"));
    assert!(!has_rule(&post_scan.issues, "RGESN-4.8"));

    // 4. Shell completions emit non-empty scripts for zsh & bash
    for sh in ["zsh", "bash"] {
        let comp = Command::new(bin)
            .args(["completions", sh])
            .output()
            .unwrap();
        assert!(comp.status.success());
        let txt = String::from_utf8_lossy(&comp.stdout);
        assert!(txt.contains("ecoscan"));
    }
}

#[test]
fn cli_topology_monorepo_markdown_svg_trends_and_org_export() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("acme-mono");
    let rust_pkg = root.join("apps/api");
    let web_pkg = root.join("apps/web");
    let py_pkg = root.join("apps/ml");
    std::fs::create_dir_all(&rust_pkg).unwrap();
    std::fs::create_dir_all(&web_pkg).unwrap();
    std::fs::create_dir_all(&py_pkg).unwrap();

    std::fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nmembers = [\"apps/api\"]\n",
    )
    .unwrap();
    std::fs::write(
        rust_pkg.join("Cargo.toml"),
        "[package]\nname = \"api\"\nversion = \"0.1.0\"\n[dependencies]\naxum = \"0.7\"\n",
    )
    .unwrap();
    std::fs::write(
        rust_pkg.join("main.rs"),
        "pub fn ping() -> &'static str { \"ok\" }\n",
    )
    .unwrap();
    std::fs::write(
        web_pkg.join("package.json"),
        "{\"name\":\"web\",\"dependencies\":{\"next\":\"14.0.0\",\"react\":\"18.2.0\"}}\n",
    )
    .unwrap();
    std::fs::write(
        py_pkg.join("requirements.txt"),
        "fastapi==0.110.0\ntorch==2.2.0\n",
    )
    .unwrap();
    std::fs::write(
        py_pkg.join("train.py"),
        "def run():\n    q = \"SELECT * FROM events\"\n    return q\n",
    )
    .unwrap();

    let bin = env!("CARGO_BIN_EXE_ecoscan");
    let db_path = tmp.path().join("enterprise.db");
    let html_path = tmp.path().join("trend-report.html");

    // Two scans populate SQLite history -> second scan renders inline SVG trend chart
    for _ in 0..2 {
        let out = Command::new(bin)
            .args([
                "scan",
                root.to_str().unwrap(),
                "--org",
                "acme-corp",
                "--team",
                "green-platform",
                "--service",
                "billing-suite",
                "--env",
                "prod",
                "--carbon",
                "--profile",
                "onprem",
                "--max-critical",
                "0",
                "--min-score",
                "50",
                "--db",
                db_path.to_str().unwrap(),
                "--html",
                html_path.to_str().unwrap(),
                "-f",
                "markdown",
            ])
            .output()
            .unwrap();
        assert!(out.status.success());
        let md = String::from_utf8_lossy(&out.stdout);
        assert!(md.contains("Monorepo"));
        assert!(md.contains("CRITICAL"));
        assert!(md.contains("HIGH (Major)"));
        assert!(md.contains("Quality Gate"));
        assert!(md.contains("Axum"));
        assert!(md.contains("Next.js"));
        assert!(md.contains("FastAPI"));
        assert!(md.contains("PyTorch"));
    }

    let html_content = std::fs::read_to_string(&html_path).unwrap();
    assert!(html_content.contains("Eco-Health Score Trend"));
    assert!(html_content.contains("<svg viewBox="));
    assert!(html_content.contains("Monorepo"));

    // Export multi-tenant dashboard JSON payload
    let export_cmd = Command::new(bin)
        .args([
            "export",
            "--db",
            db_path.to_str().unwrap(),
            "--org",
            "acme-corp",
            "--team",
            "green-platform",
        ])
        .output()
        .unwrap();
    assert!(export_cmd.status.success());
    let payload: ecoscan::telemetry::DashboardExportPayload =
        serde_json::from_slice(&export_cmd.stdout).unwrap();
    assert_eq!(payload.total_scans, 2);
    assert_eq!(payload.scans[0].org_name.as_deref(), Some("acme-corp"));
    assert_eq!(
        payload.scans[0].team_name.as_deref(),
        Some("green-platform")
    );
    assert_eq!(payload.scans[0].repo_topology.as_deref(), Some("monorepo"));
}

#[test]
fn cli_go_cpp_ruby_terraform_ci_helm_callgraph_and_correlate() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    std::fs::create_dir_all(root.join(".github/workflows")).unwrap();

    // Go
    std::fs::write(
        root.join("worker.go"),
        "package main\nimport (\n\"fmt\"\n\"net/http\"\n)\nfunc work(ids []string) {\n  var out []string\n  for _, id := range ids {\n    out = append(out, fmt.Sprintf(\"%s\", id))\n    _, _ = http.Get(\"https://x.local/\" + id)\n  }\n  _ = out\n}\n",
    )
    .unwrap();
    // C++
    std::fs::write(
        root.join("render.cpp"),
        "#include <iostream>\n#include <vector>\nvoid draw(std::vector<int> xs) {\n  for (int x : xs) {\n    std::cout << x << std::endl;\n  }\n}\n",
    )
    .unwrap();
    // Ruby
    std::fs::write(
        root.join("export.rb"),
        "User.all.each do |u|\n  Order.where(user_id: u.id)\nend\n",
    )
    .unwrap();
    // Terraform
    std::fs::write(
        root.join("infra.tf"),
        "provider \"aws\" {\n  region = \"us-east-1\"\n}\nresource \"aws_instance\" \"dev_api\" {\n  instance_type = \"m5.2xlarge\"\n  root_block_device {\n    volume_type = \"gp2\"\n  }\n}\n",
    )
    .unwrap();
    // CI workflow & Helm values
    std::fs::write(
        root.join(".github/workflows/ci.yml"),
        "on:\n  push:\n    branches: [main]\njobs:\n  build:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/setup-node@v4\n",
    )
    .unwrap();
    std::fs::write(
        root.join("values.yaml"),
        "replicaCount: 4\nautoscaling:\n  enabled: false\n",
    )
    .unwrap();
    // Cross-file Call-Graph N+1 (Python)
    std::fs::write(
        root.join("repo.py"),
        "def fetch_invoice_rows(cust_id):\n    return cursor.execute('SELECT id FROM invoices WHERE cid = %s', (cust_id,))\n",
    )
    .unwrap();
    std::fs::write(
        root.join("handler.py"),
        "def sync_customers(customers):\n    for c in customers:\n        fetch_invoice_rows(c.id)\n",
    )
    .unwrap();

    let db_path = root.join("telemetry.db");
    let bin = env!("CARGO_BIN_EXE_ecoscan");
    let scan_out = Command::new(bin)
        .args([
            "scan",
            root.to_str().unwrap(),
            "--carbon",
            "--profile",
            "onprem",
            "--db",
            db_path.to_str().unwrap(),
            "-f",
            "json",
        ])
        .output()
        .unwrap();
    assert!(scan_out.status.success());
    let env: ecoscan::telemetry::EnrichedScanEnvelope =
        serde_json::from_slice(&scan_out.stdout).unwrap();

    for expected in [
        "GO-01",
        "GO-02",
        "GO-03",
        "GCI606",
        "CPP-01",
        "CPP-02",
        "RB-01",
        "RB-02",
        "TF-01",
        "TF-02",
        "TF-04",
        "CI-01",
        "CI-02",
        "CI-03",
        "HELM-01",
        "CALLGRAPH-N1",
    ] {
        assert!(
            has_rule(&env.report.issues, expected),
            "Missing rule {expected} across polyglot scan"
        );
    }

    // Telemetry Correlation (`kepler` Prometheus & `codecarbon` CSV)
    let kepler_prom = root.join("kepler.prom");
    std::fs::write(
        &kepler_prom,
        "kepler_container_package_watts{pod=\"worker\"} 18.75\n",
    )
    .unwrap();
    let corr_k = Command::new(bin)
        .args([
            "correlate",
            "--source",
            "kepler",
            "--file",
            kepler_prom.to_str().unwrap(),
            "--db",
            db_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(corr_k.status.success());
    assert!(String::from_utf8_lossy(&corr_k.stdout).contains("18.75 W"));

    let cc_csv = root.join("emissions.csv");
    std::fs::write(
        &cc_csv,
        "timestamp,project_name,emissions,cpu_power,gpu_power,ram_power,energy_consumed,region\n2026-12-13T00:00:00Z,ml-job,0.025,50.0,0.0,4.0,0.08,eu-north-1\n",
    )
    .unwrap();
    let corr_c = Command::new(bin)
        .args([
            "correlate",
            "--source",
            "codecarbon",
            "--file",
            cc_csv.to_str().unwrap(),
            "--db",
            db_path.to_str().unwrap(),
            "-f",
            "json",
        ])
        .output()
        .unwrap();
    assert!(corr_c.status.success());
    let parsed_cc: Vec<ecoscan::telemetry::TelemetrySample> =
        serde_json::from_slice(&corr_c.stdout).unwrap();
    assert_eq!(parsed_cc.len(), 1);
    assert_eq!(parsed_cc[0].measured_co2_g, Some(25.0));
}

#[test]
fn cli_estimate_instance_graviton_grid_json_and_audit_thresholds() {
    let tmp = TempDir::new().unwrap();
    let grid_json = tmp.path().join("electricity-maps.json");
    std::fs::write(
        &grid_json,
        "{\"zone\":\"US-CAL-CISO\",\"carbonIntensity\":210.5}\n",
    )
    .unwrap();

    let bin = env!("CARGO_BIN_EXE_ecoscan");
    let est_out = Command::new(bin)
        .args([
            "estimate",
            "tests/fixtures",
            "--profile",
            "aws-us-east-1",
            "--instance",
            "m6i.xlarge",
            "--grid-json",
            grid_json.to_str().unwrap(),
            "-f",
            "json",
        ])
        .output()
        .unwrap();
    assert!(est_out.status.success());
    let est: ecoscan::carbon::CarbonEstimateReport =
        serde_json::from_slice(&est_out.stdout).unwrap();
    assert_eq!(est.profile.instance_type.as_deref(), Some("m6i.xlarge"));
    assert_eq!(est.profile.carbon_intensity_g_kwh, 210.5);
    assert_eq!(est.region_comparison.len(), 5);
    let arm = est
        .arm_comparison
        .expect("Expected ARM64 migration comparison");
    assert_eq!(arm.recommended_instance, "m7g.xlarge");
    assert!(arm.co2_saved_kg_year > 0.0);

    // Dependency SBOM / Lockfile / Bundle Carbon Auditor
    let app = tmp.path().join("web-app");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(
        app.join("package.json"),
        r#"{"name":"web-app","dependencies":{"moment":"2.29.4","lodash":"4.17.21"}}"#,
    )
    .unwrap();
    std::fs::write(
        app.join("package-lock.json"),
        r#"{"packages":{"node_modules/semver":{"version":"6.3.1"},"node_modules/x/node_modules/semver":{"version":"7.5.4"}}}"#,
    )
    .unwrap();

    let audit_ok = Command::new(bin)
        .args(["audit", app.to_str().unwrap(), "-f", "json"])
        .output()
        .unwrap();
    assert!(audit_ok.status.success());
    let audit_rep: ecoscan::audit::DependencyAuditReport =
        serde_json::from_slice(&audit_ok.stdout).unwrap();
    assert_eq!(audit_rep.duplicate_packages.len(), 1);
    assert_eq!(audit_rep.heavy_dependencies.len(), 2);

    // Threshold enforcement exits 1 when bundle KB budget is exceeded
    let audit_fail = Command::new(bin)
        .args(["audit", app.to_str().unwrap(), "--max-bundle-kb", "10"])
        .output()
        .unwrap();
    assert_eq!(audit_fail.status.code(), Some(1));
}

#[test]
fn cli_flutter_rust_aws_wsg_gr491_and_green_ai_rules() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    // Flutter pubspec + Dart source exercising all creedengo-flutter-mobile + shared GCI rules
    std::fs::write(
        root.join("pubspec.yaml"),
        "name: eco_mobile_app\ndependencies:\n  flutter:\n    sdk: flutter\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("lib")).unwrap();
    std::fs::write(
        root.join("lib/main.dart"),
        r#"
import 'dart:async';

class Dashboard extends StatefulWidget {
  late CameraController cam;
  Widget build(BuildContext context) {
    final c = TextEditingController();
    Timer.periodic(const Duration(milliseconds: 200), (_) {});
    controller.repeat();
    WakelockPlus.enable();
    setScreenBrightness(1.0);
    final acc = LocationAccuracy.high;
    final flash = FlashMode.torch;
    for (final id in ids) {
      http.get(Uri.parse('https://api.example.com/' + id));
    }
    return ListView(children: items.map((i) => Text(i)).toList());
  }
}
"#,
    )
    .unwrap();

    // Rust analyzer coverage (creedengo-rust RS-01..RS-04 + GR491-API)
    std::fs::write(
        root.join("worker.rs"),
        r#"
use std::fs::File;

pub fn collect_count(items: &[i32]) -> usize {
    items.iter().collect::<Vec<_>>().len()
}

pub fn borrow_check(val: &i32) -> usize {
    val.to_string().as_str().len()
}

pub fn loop_open() {
    for _ in 0..3 {
        let _ = File::open("data.bin");
    }
}

pub async fn load_async() {
    let _ = std::fs::read_to_string("cfg.toml");
}

pub fn build_graphql() {
    let _ = Schema::build(Query, EmptyMutation, EmptySubscription);
}
"#,
    )
    .unwrap();

    // AWS Well-Architected Sustainability Pillar (Terraform + Kubernetes)
    std::fs::create_dir_all(root.join("infra")).unwrap();
    std::fs::write(
        root.join("infra/main.tf"),
        r#"
resource "aws_lambda_function" "api" {
  function_name = "eco-api"
  runtime       = "python3.11"
  handler       = "app.handler"
}

resource "aws_instance" "web" {
  ami           = "ami-123456"
  instance_type = "m6i.large"
}

resource "aws_cloudwatch_log_group" "app" {
  name = "/aws/lambda/eco-api"
}

resource "aws_nat_gateway" "nat" {
  allocation_id = "eipalloc-123"
  subnet_id     = "subnet-123"
}
"#,
    )
    .unwrap();

    std::fs::create_dir_all(root.join("k8s")).unwrap();
    std::fs::write(
        root.join("k8s/deploy.yaml"),
        "apiVersion: apps/v1\nkind: Deployment\nmetadata:\n  name: api\nspec:\n  replicas: 3\n  template:\n    spec:\n      containers:\n        - name: api\n          image: myorg/api:1.2.0\n          resources:\n            requests:\n              cpu: \"250m\"\n              memory: \"256Mi\"\n            limits:\n              cpu: \"500m\"\n              memory: \"512Mi\"\n",
    )
    .unwrap();

    // W3C WSG & INR GR491 / CNUMR (HTML + JS)
    std::fs::create_dir_all(root.join("web")).unwrap();
    std::fs::write(
        root.join("web/index.html"),
        "<!doctype html><html><head><script src=\"https://cdn.example.com/analytics.js\"></script></head><body><video autoplay src=\"hero.mp4\"></video></body></html>\n",
    )
    .unwrap();
    std::fs::write(
        root.join("web/server.js"),
        r#"
const app = express();
const server = new ApolloServer({ typeDefs, resolvers });
document.write("<p>hello</p>");
for (let i = 0; i < 10; i++) {
  console.log(i);
}
app.listen(3000);
"#,
    )
    .unwrap();

    // Green AI (PyTorch DataLoader, zero_grad, bounded LLM max_tokens)
    std::fs::create_dir_all(root.join("ai")).unwrap();
    std::fs::write(
        root.join("ai/train.py"),
        r#"
loader = DataLoader(dataset, batch_size=32)
optimizer.zero_grad()
resp = client.chat.completions.create(model="gpt-4o", messages=[])
"#,
    )
    .unwrap();

    let bin = env!("CARGO_BIN_EXE_ecoscan");

    // Verify AWS Sustainability catalog filter lists 4 rules
    let aws_rules_out = Command::new(bin)
        .args(["rules", "--source", "aws-sus", "-f", "json"])
        .output()
        .unwrap();
    assert!(aws_rules_out.status.success());
    let aws_rules: Vec<serde_json::Value> = serde_json::from_slice(&aws_rules_out.stdout).unwrap();
    assert_eq!(aws_rules.len(), 4);

    // Check CLI catalogue completeness against the registry
    let all_rules_out = Command::new(bin)
        .args(["rules", "-f", "json"])
        .output()
        .unwrap();
    assert!(all_rules_out.status.success());
    let all_rules: Vec<serde_json::Value> = serde_json::from_slice(&all_rules_out.stdout).unwrap();
    assert_eq!(all_rules.len(), ecoscan::registry::all_rules().len());

    let langs_out = Command::new(bin).arg("languages").output().unwrap();
    assert!(langs_out.status.success());
    let langs_text = String::from_utf8_lossy(&langs_out.stdout);
    assert!(langs_text.contains("Dart / Flutter"));

    // Run full polyglot scan against temp repo
    let scan_out = Command::new(bin)
        .args(["scan", root.to_str().unwrap(), "--no-history", "-f", "json"])
        .output()
        .unwrap();
    assert!(scan_out.status.success());
    let env: ecoscan::telemetry::EnrichedScanEnvelope =
        serde_json::from_slice(&scan_out.stdout).unwrap();

    assert!(
        env.project.frameworks.iter().any(|f| f == "Flutter"),
        "Expected Flutter framework in topology: {:?}",
        env.project
    );

    for expected in [
        "GCI201",
        "GCI202",
        "GCI203-DART",
        "GCI531-DART",
        "GCI532-DART",
        "GCI534-DART",
        "GCI535-DART",
        "GCI536-DART",
        "GCI522",
        "GCI523",
        "GCI530",
        "GCI79",
        "RS-01",
        "RS-02",
        "RS-03",
        "RS-04",
        "AWS-SUS02-K8S",
        "AWS-SUS03-ARM",
        "AWS-SUS04-LOGS",
        "AWS-SUS04-NET",
        "WSG-2.9",
        "WSG-3.2",
        "WSG-3.5",
        "WSG-4.3",
        "GR491-API",
        "AI-01",
        "AI-02",
        "AI-03",
    ] {
        assert!(
            has_rule(&env.report.issues, expected),
            "Missing rule {expected} in scan issues"
        );
    }

    // Verify auto-fix strips autoplay from HTML (GCI36 / WSG-2.9)
    let fix_out = Command::new(bin)
        .args(["fix", root.join("web/index.html").to_str().unwrap()])
        .output()
        .unwrap();
    assert!(fix_out.status.success());
    let fixed_html = std::fs::read_to_string(root.join("web/index.html")).unwrap();
    assert!(!fixed_html.contains("autoplay"));
    assert!(fixed_html.contains("preload=\"none\""));
}

#[test]
fn cli_modern_console_ecoscore_methodology_comparison_and_guidance() {
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path().join("green-checkout");
    std::fs::create_dir_all(&repo).unwrap();
    let db_path = tmp.path().join("ui-history.db");

    git_cmd(&repo, &["init"]);
    git_cmd(&repo, &["config", "user.name", "Eco Dev"]);
    git_cmd(&repo, &["config", "user.email", "eco@example.com"]);
    git_cmd(
        &repo,
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/acme/green-checkout.git",
        ],
    );

    // Scan #1: Spotless clean Python codebase -> 100.0/100 + celebration guidance
    std::fs::write(
        repo.join("app.py"),
        "def add(a: int, b: int) -> int:\n    return a + b\n",
    )
    .unwrap();
    git_cmd(&repo, &["add", "."]);
    git_cmd(&repo, &["commit", "-m", "clean baseline"]);

    let bin = env!("CARGO_BIN_EXE_ecoscan");
    let clean_out = Command::new(bin)
        .args([
            "scan",
            repo.to_str().unwrap(),
            "--profile",
            "onprem",
            "--team",
            "platform-green",
            "--org",
            "acme",
            "--service",
            "checkout-api",
            "--env",
            "prod",
            "--db",
            db_path.to_str().unwrap(),
            "--no-color",
        ])
        .output()
        .unwrap();
    assert!(clean_out.status.success());
    let s1 = String::from_utf8_lossy(&clean_out.stdout);
    for expected in [
        "ecoCode v0.0.1",
        "green-checkout",
        "acme/green-checkout",
        "platform-green",
        "Python",
        "100.0/100",
        "Grade A+",
        "Total Energy",
        "Energy Waste",
        "CO2 Emissions",
        "ISO 21031 SCI",
        "Eco-Score Methodology",
        "S_density",
        "S_debt",
        "Severity Distribution & Breakdown",
        "BASELINE RECORDED",
        "Spotless Sustainability Baseline",
    ] {
        assert!(
            s1.contains(expected),
            "Clean console output missing '{expected}':\n{s1}"
        );
    }

    // Scan #2: Introduce SQL + polling waste -> shows 9-col table, prev comparison & regression
    std::fs::write(
        repo.join("app.py"),
        "import time\nfor i in range(5):\n    time.sleep(0.05)\nq = \"SELECT * FROM orders\"\n",
    )
    .unwrap();

    let dirty_out = Command::new(bin)
        .args([
            "scan",
            repo.to_str().unwrap(),
            "--profile",
            "onprem",
            "--team",
            "platform-green",
            "--org",
            "acme",
            "--db",
            db_path.to_str().unwrap(),
            "--no-color",
        ])
        .output()
        .unwrap();
    assert!(dirty_out.status.success());
    let s2 = String::from_utf8_lossy(&dirty_out.stdout);
    for expected in [
        "Severity",
        "Rule ID",
        "Rule Name",
        "Issue Type",
        "Issues",
        "Suggested Fix",
        "File Name",
        "Comparison vs Previous Scan",
        "vs Scan #1",
        "Previous : Scan #1 on",
        "Energy Used :",
        "Energy Waste:",
        "CO2 Impact  :",
        "Developer Guidance & Next Steps",
    ] {
        assert!(
            s2.contains(expected),
            "Comparison console output missing '{expected}':\n{s2}"
        );
    }
    assert!(!s2.contains("Spotless Sustainability Baseline"));
}

#[test]
fn cli_otlp_push_web_dashboard_carbon_toml_calibrate_and_multihop_n1() {
    use ecoscan::server::handle_http_request;
    use ecoscan::storage::HistoryStore;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    let bin = env!("CARGO_BIN_EXE_ecoscan");
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let db_path = tmp.path().join("history.sqlite");

    // 1. `ecoscan init` emits declarative [carbon] config block
    let init_out = Command::new(bin)
        .args(["init", repo.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(init_out.status.success());
    let init_toml = std::fs::read_to_string(repo.join(".ecoscan.toml")).unwrap();
    assert!(
        init_toml.contains("[carbon]"),
        "init TOML missing [carbon] section:\n{init_toml}"
    );

    // Configure clean Nordic AWS region via [carbon] TOML override
    std::fs::write(
        repo.join(".ecoscan.toml"),
        "[carbon]\nprofile = \"aws-eu-north-1\"\n",
    )
    .unwrap();

    // Seed multi-hop cross-file CALLGRAPH-N1 Python chain + additional findings + pnpm lockfile
    std::fs::write(
        repo.join("repo.py"),
        "def fetch_orders(uid):\n    return cursor.execute('SELECT id FROM orders WHERE uid=%s', (uid,))\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("service.py"),
        "def hydrate_account(uid):\n    return fetch_orders(uid)\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("api.py"),
        "from functools import lru_cache\n\n@lru_cache(maxsize=None)\ndef cached_cfg(k):\n    return k\n\ndef batch_export(users):\n    for u in users:\n        hydrate_account(u.id)\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("page.html"),
        "<html><head><script src=\"/app.js\"></script></head><body><img src=\"hero.jpg\"></body></html>\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("pnpm-lock.yaml"),
        "packages:\n  /left-pad@1.2.0:\n  /left-pad@1.3.0:\n",
    )
    .unwrap();

    // 2. First scan populates history & verifies [carbon] profile from .ecoscan.toml
    let scan1 = Command::new(bin)
        .current_dir(&repo)
        .args([
            "scan",
            ".",
            "-f",
            "json",
            "--db",
            db_path.to_str().unwrap(),
            "--org",
            "acme",
            "--team",
            "greenops",
        ])
        .output()
        .unwrap();
    assert!(
        scan1.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&scan1.stderr)
    );
    let scan1_json: serde_json::Value = serde_json::from_slice(&scan1.stdout).unwrap();
    assert_eq!(
        scan1_json["carbon"]["profile"]["profile_name"].as_str(),
        Some("aws-eu-north-1")
    );
    let issues_arr = scan1_json["issues"].as_array().unwrap();
    assert!(issues_arr.iter().any(|i| {
        i["rule_id"].as_str() == Some("CALLGRAPH-N1")
            && i["message"].as_str().unwrap_or("").contains("2-hop")
            && i["message"].as_str().unwrap_or("").contains("repo.py:1")
    }));

    // 3. Second scan with --top 2, COLUMNS=200, and --html checks terminal cap, wide layout & HTML parity
    let html_out = tmp.path().join("report.html");
    let scan2 = Command::new(bin)
        .current_dir(&repo)
        .env("COLUMNS", "200")
        .args([
            "scan",
            ".",
            "--top",
            "2",
            "--no-color",
            "--db",
            db_path.to_str().unwrap(),
            "--html",
            html_out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(scan2.status.success());
    let scan2_stdout = String::from_utf8_lossy(&scan2.stdout);
    assert!(
        scan2_stdout.contains("Showing top 2 of"),
        "Missing --top truncation notice:\n{scan2_stdout}"
    );
    let html = std::fs::read_to_string(&html_out).unwrap();
    for expected in [
        "Eco-Score Methodology",
        "Annual scenario with hypothetical savings",
        "Comparison vs Previous Scan (#1",
    ] {
        assert!(html.contains(expected), "HTML report missing '{expected}'");
    }

    // 4. OpenTelemetry OTLP push: schema verification + fail-closed (`--otlp-strict`) vs warn-only + live loopback when permitted
    use ecoscan::telemetry::{build_otlp_metrics_from_envelope, EnrichedScanEnvelope};
    let parsed_scan: ecoscan::model::ScanReport = serde_json::from_slice(&scan1.stdout).unwrap();
    let sample_env = EnrichedScanEnvelope {
        measurement: None,
        report: parsed_scan,
        organization: Default::default(),
        project: Default::default(),
        quality_gate: Default::default(),
        carbon: serde_json::from_value(scan1_json["carbon"].clone()).ok(),
        history: None,
    };
    let otlp_payload = build_otlp_metrics_from_envelope(&sample_env);
    let metric_names: Vec<&str> = otlp_payload["resourceMetrics"][0]["scopeMetrics"][0]["metrics"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m["name"].as_str())
        .collect();
    for expected in [
        "ecoscan.eco_score",
        "ecoscan.sqale.debt_ratio",
        "ecoscan.issues.count",
        "ecoscan.energy.annual",
        "ecoscan.carbon.sci",
    ] {
        assert!(
            metric_names.contains(&expected),
            "Missing OTLP metric {expected} in {metric_names:?}"
        );
    }

    // Verify --otlp-strict fails closed on unreachable endpoint, while non-strict warns cleanly
    let dead_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let dead_addr = dead_listener.local_addr().unwrap();
    drop(dead_listener);
    let dead_endpoint = format!("http://{dead_addr}");
    let strict_fail = Command::new(bin)
        .current_dir(&repo)
        .args([
            "scan",
            ".",
            "--no-history",
            "--no-color",
            "--otlp",
            &dead_endpoint,
            "--otlp-strict",
        ])
        .output()
        .unwrap();
    assert!(!strict_fail.status.success());

    let non_strict_warn = Command::new(bin)
        .current_dir(&repo)
        .args([
            "scan",
            ".",
            "--no-history",
            "--no-color",
            "--otlp",
            &dead_endpoint,
        ])
        .output()
        .unwrap();
    assert!(non_strict_warn.status.success());
    assert!(String::from_utf8_lossy(&non_strict_warn.stderr).contains("Warning: OTLP push failed"));

    // Live localhost socket check when loopback TCP connect is permitted by host sandbox
    if let Ok(listener) = TcpListener::bind("127.0.0.1:0") {
        let addr = listener.local_addr().unwrap();
        let probe_stream = std::net::TcpStream::connect(addr);
        if let Ok(s) = probe_stream {
            drop(s);
            let _ = listener.accept();
            let handle = thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut raw = Vec::new();
                let mut chunk = [0u8; 4096];
                loop {
                    let n = stream.read(&mut chunk).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    raw.extend_from_slice(&chunk[..n]);
                    let text = String::from_utf8_lossy(&raw);
                    if let Some(hdr_end) = text.find("\r\n\r\n") {
                        let cl = text[..hdr_end]
                            .lines()
                            .find_map(|l| {
                                let (k, v) = l.split_once(':')?;
                                if k.eq_ignore_ascii_case("content-length") {
                                    v.trim().parse::<usize>().ok()
                                } else {
                                    None
                                }
                            })
                            .unwrap_or(0);
                        if raw.len() >= hdr_end + 4 + cl {
                            break;
                        }
                    }
                }
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
                );
                let _ = stream.flush();
                String::from_utf8_lossy(&raw).into_owned()
            });

            let endpoint = format!("http://{addr}");
            let otlp_scan = Command::new(bin)
                .current_dir(&repo)
                .args([
                    "scan",
                    ".",
                    "--no-history",
                    "--no-color",
                    "--otlp",
                    &endpoint,
                    "--otlp-strict",
                ])
                .output()
                .unwrap();
            assert!(otlp_scan.status.success());
            let captured_http = handle.join().unwrap();
            assert!(captured_http.starts_with("POST /v1/metrics HTTP/1.1"));
            assert!(!captured_http
                .to_ascii_lowercase()
                .contains("authorization:"));
            let rejected = Command::new(bin)
                .current_dir(&repo)
                .args([
                    "scan",
                    ".",
                    "--no-history",
                    "--otlp",
                    &endpoint,
                    "--otlp-header",
                    "Authorization=Bearer test-token",
                    "--otlp-strict",
                ])
                .output()
                .unwrap();
            assert!(!rejected.status.success());
            assert!(String::from_utf8_lossy(&rejected.stderr).contains("anonymous loopback"));
        }
    }

    // 5. `ecoscan export -f otlp --db <db>`
    let export_otlp = Command::new(bin)
        .args(["export", "-f", "otlp", "--db", db_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(export_otlp.status.success());
    let export_json: serde_json::Value = serde_json::from_slice(&export_otlp.stdout).unwrap();
    assert!(export_json.get("resourceMetrics").is_some());

    // 6. `ecoscan correlate --source kepler --file <prom> --calibrate`
    let prom_path = tmp.path().join("kepler.prom");
    std::fs::write(
        &prom_path,
        "# HELP kepler_container_watts_total Power\nkepler_container_watts_total{container=\"api\"} 164.0\n",
    )
    .unwrap();
    let cal_out = Command::new(bin)
        .args([
            "correlate",
            "--source",
            "kepler",
            "--file",
            prom_path.to_str().unwrap(),
            "--calibrate",
            "--db",
            db_path.to_str().unwrap(),
            "--no-color",
        ])
        .output()
        .unwrap();
    assert!(
        cal_out.status.success(),
        "correlate failed: {}",
        String::from_utf8_lossy(&cal_out.stderr)
    );
    let cal_stdout = String::from_utf8_lossy(&cal_out.stdout);
    assert!(cal_stdout.contains("Telemetry Energy Calibration"));
    assert!(cal_stdout.contains("Static Model"));

    // 7. Expanded lockfile audit (`pnpm-lock.yaml`) & preset alias `aws-us`
    let audit_out = Command::new(bin)
        .args(["audit", repo.to_str().unwrap(), "-f", "json"])
        .output()
        .unwrap();
    assert!(audit_out.status.success());
    let audit_json: serde_json::Value = serde_json::from_slice(&audit_out.stdout).unwrap();
    assert!(audit_json["duplicate_packages"]
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["package"].as_str() == Some("left-pad")));

    let est_alias = Command::new(bin)
        .args([
            "estimate",
            repo.to_str().unwrap(),
            "--profile",
            "aws-us",
            "-f",
            "json",
        ])
        .output()
        .unwrap();
    assert!(est_alias.status.success());
    let est_json: serde_json::Value = serde_json::from_slice(&est_alias.stdout).unwrap();
    assert_eq!(
        est_json["profile"]["profile_name"].as_str(),
        Some("aws-us-east-1")
    );

    // 8. Local Web Dashboard HTTP router backed by the real SQLite history store
    let store = HistoryStore::open(&db_path).unwrap();
    let (st_health, _, body_health) =
        handle_http_request(&store, "GET /api/health HTTP/1.1", None, None, None);
    assert_eq!(st_health, 200);
    assert!(String::from_utf8_lossy(&body_health).contains("\"status\":\"ok\""));

    let (st_api, _, body_api) = handle_http_request(
        &store,
        "GET /api/dashboard?org=acme HTTP/1.1",
        None,
        None,
        None,
    );
    assert_eq!(st_api, 200);
    let dash_json: serde_json::Value = serde_json::from_slice(&body_api).unwrap();
    assert!(!dash_json["scans"].as_array().unwrap().is_empty());
    assert!(!dash_json["top_rules"].as_array().unwrap().is_empty());
}

#[test]
fn cli_incremental_sha256_cache_and_dead_code_orphan_asset_pruning() {
    let bin = env!("CARGO_BIN_EXE_ecoscan");
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path().join("web-app");
    std::fs::create_dir_all(repo.join("assets")).unwrap();
    let db_path = tmp.path().join("cache-history.db");

    std::fs::write(
        repo.join("helpers.ts"),
        "export function publicFn(x: number) { return usedInternal(x); }\n\
         function usedInternal(n: number) { return n + 2; }\n\
         function deadInternalHelper(z: number) { return z * 7; }\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("utils.ts"),
        "export function formatLabel(s: string) { return s.trim(); }\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("index.ts"),
        "import { publicFn } from './helpers';\nimport { formatLabel } from './utils';\nconsole.log(formatLabel('ok'), publicFn(1));\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("orphan_legacy.ts"),
        "export function staleLegacyHelper() { return 99; }\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("index.html"),
        "<!doctype html><html><body><img src=\"assets/used-logo.png\" loading=\"lazy\"></body></html>\n",
    )
    .unwrap();
    std::fs::write(repo.join("assets/used-logo.png"), vec![1u8; 2048]).unwrap();
    std::fs::write(repo.join("assets/unused-hero.png"), vec![2u8; 4096]).unwrap();

    // 1. Cold scan detects GSF-09, GMT-04, WSG-3.9 cleanly and warms SQLite v5 file_scan_cache
    let cold_json = Command::new(bin)
        .args([
            "scan",
            repo.to_str().unwrap(),
            "--db",
            db_path.to_str().unwrap(),
            "-f",
            "json",
        ])
        .output()
        .unwrap();
    assert!(cold_json.status.success());
    let cold_val: serde_json::Value = serde_json::from_slice(&cold_json.stdout).unwrap();
    let issues = cold_val["issues"].as_array().unwrap();
    assert!(issues.iter().any(|i| {
        i["rule_id"].as_str() == Some("GSF-09")
            && i["message"]
                .as_str()
                .unwrap_or("")
                .contains("deadInternalHelper")
    }));
    assert!(issues.iter().any(|i| {
        i["rule_id"].as_str() == Some("GMT-04")
            && i["message"]
                .as_str()
                .unwrap_or("")
                .contains("orphan_legacy.ts")
    }));
    assert!(issues.iter().any(|i| {
        i["rule_id"].as_str() == Some("WSG-3.9")
            && i["message"]
                .as_str()
                .unwrap_or("")
                .contains("unused-hero.png")
    }));
    assert!(!issues.iter().any(|i| {
        i["rule_id"].as_str() == Some("WSG-3.9")
            && i["message"]
                .as_str()
                .unwrap_or("")
                .contains("used-logo.png")
    }));

    // 2. Warm scan on unmodified repo hits all 5 scanned code/markup files cleanly
    let warm_out = Command::new(bin)
        .args([
            "scan",
            repo.to_str().unwrap(),
            "--db",
            db_path.to_str().unwrap(),
            "--no-color",
        ])
        .output()
        .unwrap();
    assert!(warm_out.status.success());
    let warm_stdout = String::from_utf8_lossy(&warm_out.stdout);
    assert!(
        warm_stdout.contains("Incremental Cache : 5 hit(s), 0 refreshed"),
        "Expected full cache hits on warm scan:\n{warm_stdout}"
    );

    // 3. Edit 1 file -> 4 cache hits + 1 refreshed
    std::fs::write(
        repo.join("helpers.ts"),
        "export function publicFn(x: number) { return usedInternal(x); }\n\
         function usedInternal(n: number) { return n + 3; }\n\
         function deadInternalHelper(z: number) { return z * 8; }\n",
    )
    .unwrap();
    let partial_out = Command::new(bin)
        .args([
            "scan",
            repo.to_str().unwrap(),
            "--db",
            db_path.to_str().unwrap(),
            "--no-color",
        ])
        .output()
        .unwrap();
    assert!(partial_out.status.success());
    let partial_stdout = String::from_utf8_lossy(&partial_out.stdout);
    assert!(
        partial_stdout.contains("Incremental Cache : 4 hit(s), 1 refreshed"),
        "Expected 4 hits / 1 refresh after single-file edit:\n{partial_stdout}"
    );

    // 4. --no-cache bypasses incremental cache
    let bypass_out = Command::new(bin)
        .args([
            "scan",
            repo.to_str().unwrap(),
            "--db",
            db_path.to_str().unwrap(),
            "--no-cache",
            "--no-color",
        ])
        .output()
        .unwrap();
    assert!(bypass_out.status.success());
    assert!(!String::from_utf8_lossy(&bypass_out.stdout).contains("Incremental Cache :"));

    // 5. `history --clear-cache` clears cached entries so next scan refreshes cleanly
    let clear_out = Command::new(bin)
        .args([
            "history",
            "--clear-cache",
            "--db",
            db_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(clear_out.status.success());
    assert!(String::from_utf8_lossy(&clear_out.stdout).contains("cached file entry(ies)"));

    let post_clear = Command::new(bin)
        .args([
            "scan",
            repo.to_str().unwrap(),
            "--db",
            db_path.to_str().unwrap(),
            "--no-color",
        ])
        .output()
        .unwrap();
    assert!(post_clear.status.success());
    assert!(!String::from_utf8_lossy(&post_clear.stdout).contains("Incremental Cache :"));
}

#[test]
fn cli_changed_scan_excludes_and_regression_gate_semantics() {
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path().join("changed-repo");
    std::fs::create_dir_all(repo.join("src")).unwrap();
    std::fs::create_dir_all(repo.join("node_modules/pkg")).unwrap();

    git_cmd(&repo, &["init"]);
    git_cmd(&repo, &["config", "user.email", "ci@ecoscan.dev"]);
    git_cmd(&repo, &["config", "user.name", "EcoCI"]);

    // Baseline repo with 4 clean files and 1 existing issue in src/legacy.py
    for idx in 0..4 {
        std::fs::write(
            repo.join(format!("src/clean_{idx}.py")),
            format!("def f{idx}(x: int) -> int:\n    return x + {idx}\n"),
        )
        .unwrap();
    }
    std::fs::write(
        repo.join("src/legacy.py"),
        "def run_legacy():\n    q = \"SELECT * FROM users\"\n    return q\n",
    )
    .unwrap();
    git_cmd(&repo, &["add", "."]);
    git_cmd(&repo, &["commit", "-m", "baseline"]);

    let bin = env!("CARGO_BIN_EXE_ecoscan");
    let db_path = tmp.path().join("regression.db");

    // 1. Full baseline scan recorded into SQLite
    let full_out = Command::new(bin)
        .args([
            "scan",
            repo.to_str().unwrap(),
            "--db",
            db_path.to_str().unwrap(),
            "-f",
            "json",
        ])
        .output()
        .unwrap();
    assert!(full_out.status.success());

    // 2. Dirty src/legacy.py WITHOUT adding new findings, plus dirty node_modules/ & *.gen.py
    std::fs::write(
        repo.join("src/legacy.py"),
        "# harmless comment\ndef run_legacy():\n    q = \"SELECT * FROM users\"\n    return q\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("node_modules/pkg/bad.js"),
        "setInterval(() => { console.log('poll'); }, 50);\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("src/skip.gen.py"),
        "def bad_gen():\n    return \"SELECT * FROM events\"\n",
    )
    .unwrap();

    // --changed must skip node_modules/ and --exclude *.gen.py, AND must NOT falsely fail
    // on score_delta density change even when --no-history is set!
    let pass_changed = Command::new(bin)
        .args([
            "scan",
            repo.to_str().unwrap(),
            "--changed",
            "--exclude",
            "*.gen.py",
            "--fail-on-regression",
            "--no-history",
            "--db",
            db_path.to_str().unwrap(),
            "-f",
            "json",
        ])
        .output()
        .unwrap();
    assert!(
        pass_changed.status.success(),
        "Expected --changed with unchanged finding + excluded files to pass regression gate, stderr: {}",
        String::from_utf8_lossy(&pass_changed.stderr)
    );
    let pass_env: ecoscan::telemetry::EnrichedScanEnvelope =
        serde_json::from_slice(&pass_changed.stdout).unwrap();
    assert_eq!(pass_env.report.files_scanned, 1);
    assert!(pass_env.quality_gate.passed);

    // 3. Introducing a NEW finding in a dirty file MUST fail --changed --fail-on-regression (even with --no-history)
    std::fs::write(
        repo.join("src/clean_0.py"),
        "def f0(x: int) -> int:\n    try:\n        return x\n    except Exception:\n        pass\n",
    )
    .unwrap();
    let fail_changed = Command::new(bin)
        .args([
            "scan",
            repo.to_str().unwrap(),
            "--changed",
            "--exclude",
            "*.gen.py",
            "--fail-on-regression",
            "--no-history",
            "--db",
            db_path.to_str().unwrap(),
            "-f",
            "json",
        ])
        .output()
        .unwrap();
    assert_eq!(fail_changed.status.code(), Some(1));
    let fail_env: ecoscan::telemetry::EnrichedScanEnvelope =
        serde_json::from_slice(&fail_changed.stdout).unwrap();
    assert!(!fail_env.quality_gate.passed);
}

#[test]
fn cli_cache_lifecycle_and_history_clear_prune() {
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path().join("cache-app");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::write(repo.join("a.py"), "def ok(x: int) -> int:\n    return x\n").unwrap();
    let doomed = repo.join("b.py");
    std::fs::write(&doomed, "def ok2(x: int) -> int:\n    return x + 1\n").unwrap();

    let bin = env!("CARGO_BIN_EXE_ecoscan");
    let db_path = tmp.path().join("lifecycle.db");

    for _ in 0..3 {
        let out = Command::new(bin)
            .args([
                "scan",
                repo.to_str().unwrap(),
                "--db",
                db_path.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(out.status.success());
    }

    // Delete b.py on disk -> cache stats shows 2 entries, prune --missing removes 1
    std::fs::remove_file(&doomed).unwrap();
    let stats_out = Command::new(bin)
        .args([
            "cache",
            "stats",
            "--db",
            db_path.to_str().unwrap(),
            "-f",
            "json",
        ])
        .output()
        .unwrap();
    assert!(stats_out.status.success());
    let stats: ecoscan::storage::CacheStatsReport =
        serde_json::from_slice(&stats_out.stdout).unwrap();
    assert_eq!(stats.total_entries, 2);
    assert_eq!(stats.total_scans_stored, 3);

    let prune_out = Command::new(bin)
        .args([
            "cache",
            "prune",
            "--missing",
            "--db",
            db_path.to_str().unwrap(),
            "-f",
            "json",
        ])
        .output()
        .unwrap();
    assert!(prune_out.status.success());
    let prune_rep: ecoscan::storage::CachePruneReport =
        serde_json::from_slice(&prune_out.stdout).unwrap();
    assert_eq!(prune_rep.removed_missing_files, 1);
    assert_eq!(prune_rep.remaining_entries, 1);

    // `history --clear-history --keep 1 --prune` trims old scans while retaining 1
    let hist_prune = Command::new(bin)
        .args([
            "history",
            "--clear-history",
            "--keep",
            "1",
            "--prune",
            "--db",
            db_path.to_str().unwrap(),
            "-f",
            "json",
        ])
        .output()
        .unwrap();
    assert!(hist_prune.status.success());
    let hrep: ecoscan::storage::HistoryPruneReport =
        serde_json::from_slice(&hist_prune.stdout).unwrap();
    assert_eq!(hrep.deleted_scans, 2);

    let stats_after_hist: ecoscan::storage::CacheStatsReport = serde_json::from_slice(
        &Command::new(bin)
            .args([
                "cache",
                "stats",
                "--db",
                db_path.to_str().unwrap(),
                "-f",
                "json",
            ])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    assert_eq!(stats_after_hist.total_scans_stored, 1);

    // `cache clear` drops remaining cache entry to 0
    let clear_out = Command::new(bin)
        .args([
            "cache",
            "clear",
            "--db",
            db_path.to_str().unwrap(),
            "-f",
            "json",
        ])
        .output()
        .unwrap();
    assert!(clear_out.status.success());
    let cleared_val: serde_json::Value = serde_json::from_slice(&clear_out.stdout).unwrap();
    assert_eq!(cleared_val["cleared_cache_entries"].as_u64(), Some(1));
}

#[test]
fn cli_suppress_inline_and_config_modes() {
    let tmp = TempDir::new().unwrap();
    let bin = env!("CARGO_BIN_EXE_ecoscan");
    let sql_file = tmp.path().join("legacy.sql");
    std::fs::write(&sql_file, "SELECT * FROM users;\n").unwrap();

    // Confirm GCI74 is initially reported before suppression
    let scan_before = Command::new(bin)
        .args([
            "scan",
            tmp.path().to_str().unwrap(),
            "-f",
            "json",
            "--no-history",
        ])
        .output()
        .unwrap();
    assert!(scan_before.status.success());
    let env_before: ecoscan::telemetry::EnrichedScanEnvelope =
        serde_json::from_slice(&scan_before.stdout).unwrap();
    assert!(has_rule(&env_before.report.issues, "GCI74"));

    // 1. Dry-run leaves source untouched
    let dry = Command::new(bin)
        .args([
            "suppress",
            sql_file.to_str().unwrap(),
            "--line",
            "1",
            "-r",
            "GCI74",
            "--reason",
            "Approved export",
            "--dry-run",
            "-f",
            "json",
        ])
        .output()
        .unwrap();
    assert!(dry.status.success());
    assert_eq!(
        std::fs::read_to_string(&sql_file).unwrap(),
        "SELECT * FROM users;\n"
    );

    // 2. Apply inline suppression and verify scan drops finding to 0
    let apply = Command::new(bin)
        .args([
            "suppress",
            sql_file.to_str().unwrap(),
            "--line",
            "1",
            "-r",
            "GCI74",
            "--reason",
            "Approved export",
            "-f",
            "json",
        ])
        .output()
        .unwrap();
    assert!(apply.status.success());
    let outcome: ecoscan::suppress::SuppressOutcome =
        serde_json::from_slice(&apply.stdout).unwrap();
    assert!(outcome.modified);
    assert!(std::fs::read_to_string(&sql_file)
        .unwrap()
        .contains("-- ecoscan-ignore GCI74 -- Approved export"));

    let scan_after = Command::new(bin)
        .args([
            "scan",
            tmp.path().to_str().unwrap(),
            "-f",
            "json",
            "--no-history",
        ])
        .output()
        .unwrap();
    assert!(scan_after.status.success());
    let env_after: ecoscan::telemetry::EnrichedScanEnvelope =
        serde_json::from_slice(&scan_after.stdout).unwrap();
    assert!(!has_rule(&env_after.report.issues, "GCI74"));

    // 3. Config mode writes root ignore array cleanly in .ecoscan.toml
    let cfg_apply = Command::new(bin)
        .args([
            "suppress",
            "--config",
            tmp.path().to_str().unwrap(),
            "--pattern",
            "vendor_legacy/**",
            "-r",
            "GCI74",
            "-f",
            "json",
        ])
        .output()
        .unwrap();
    assert!(cfg_apply.status.success());
    let cfg = ecoscan::config::ConfigFile::load_from_dir(tmp.path()).unwrap();
    assert!(cfg.ignore.contains(&"vendor_legacy/**".to_string()));
    assert!(cfg.ignore.contains(&"GCI74".to_string()));
}

#[test]
fn cli_compare_bench_and_upgrade_subcommands() {
    let tmp = TempDir::new().unwrap();
    let bin = env!("CARGO_BIN_EXE_ecoscan");
    let db_path = tmp.path().join("bench_upgrade.db");

    // 1. `ecoscan compare`
    let cmp_out = Command::new(bin)
        .args([
            "compare",
            "aws-us-east-1",
            "aws-eu-north-1",
            "--from-instance",
            "m6i.xlarge",
            "--to-instance",
            "m7g.xlarge",
            "--from-lang",
            "python",
            "--to-lang",
            "rust",
            "-f",
            "json",
        ])
        .output()
        .unwrap();
    assert!(cmp_out.status.success());
    let cmp: ecoscan::carbon::ScenarioComparison = serde_json::from_slice(&cmp_out.stdout).unwrap();
    assert!(cmp.co2_saved_kg_year > 0.0);
    assert!(cmp.co2_delta_pct < -80.0);

    // 2. `ecoscan bench` twice with `--compare-last`
    for expect_prev in [false, true] {
        let mut args = vec![
            "bench",
            "--profile",
            "onprem",
            "--iterations",
            "2",
            "--warmup",
            "0",
            "--db",
            db_path.to_str().unwrap(),
            "-f",
            "json",
        ];
        if expect_prev {
            args.push("--compare-last");
        }
        args.extend(["--", bin, "--version"]);

        let b_out = Command::new(bin).args(&args).output().unwrap();
        assert!(
            b_out.status.success(),
            "bench stderr: {}",
            String::from_utf8_lossy(&b_out.stderr)
        );
        let brep: ecoscan::bench::BenchReport = serde_json::from_slice(&b_out.stdout).unwrap();
        assert_eq!(brep.exit_code, 0);
        assert_eq!(brep.previous.is_some(), expect_prev);
    }

    // 3. `ecoscan upgrade --archive <tar.gz>` verifies SHA-256 and replaces binary atomically
    let pkg_dir = tmp.path().join("pkg");
    std::fs::create_dir_all(&pkg_dir).unwrap();
    std::fs::write(pkg_dir.join("ecoscan"), b"#!/bin/sh\necho mock-9.9.9\n").unwrap();
    let tar_path = tmp.path().join("ecoscan-v9.9.9.tar.gz");
    let tar_res = Command::new("tar")
        .args([
            "-czf",
            tar_path.to_str().unwrap(),
            "-C",
            pkg_dir.to_str().unwrap(),
            "ecoscan",
        ])
        .status()
        .unwrap();
    assert!(tar_res.success());

    let digest = ecoscan::cache::sha256_hex(&std::fs::read(&tar_path).unwrap());
    let csum_path = tmp.path().join("ecoscan-v9.9.9.tar.gz.sha256");
    std::fs::write(&csum_path, format!("{digest}  ecoscan-v9.9.9.tar.gz\n")).unwrap();

    let installed_bin = tmp.path().join("bin").join("ecoscan");
    std::fs::create_dir_all(installed_bin.parent().unwrap()).unwrap();
    std::fs::write(&installed_bin, b"old-binary").unwrap();

    // --check validates checksum without mutating installed_bin
    let chk_out = Command::new(bin)
        .args([
            "upgrade",
            "--archive",
            tar_path.to_str().unwrap(),
            "--to",
            "9.9.9",
            "--install-path",
            installed_bin.to_str().unwrap(),
            "--check",
            "-f",
            "json",
        ])
        .output()
        .unwrap();
    assert!(chk_out.status.success());
    let chk_rep: ecoscan::upgrade::UpgradeReport = serde_json::from_slice(&chk_out.stdout).unwrap();
    assert!(chk_rep.check_only);
    assert!(!chk_rep.updated);
    assert!(chk_rep.checksum_verified);
    assert_eq!(std::fs::read(&installed_bin).unwrap(), b"old-binary");

    let up_out = Command::new(bin)
        .args([
            "upgrade",
            "--archive",
            tar_path.to_str().unwrap(),
            "--to",
            "9.9.9",
            "--install-path",
            installed_bin.to_str().unwrap(),
            "-f",
            "json",
        ])
        .output()
        .unwrap();
    assert!(up_out.status.success());
    let up_rep: ecoscan::upgrade::UpgradeReport = serde_json::from_slice(&up_out.stdout).unwrap();
    assert!(up_rep.updated);
    assert!(up_rep.checksum_verified);
    assert!(std::fs::read(&installed_bin)
        .unwrap()
        .starts_with(b"#!/bin/sh\necho mock-9.9.9"));

    // Corrupt checksum rejects upgrade cleanly
    std::fs::write(
        &csum_path,
        format!("{}  ecoscan-v9.9.9.tar.gz\n", "0".repeat(64)),
    )
    .unwrap();
    let bad_up = Command::new(bin)
        .args([
            "upgrade",
            "--archive",
            tar_path.to_str().unwrap(),
            "--checksum",
            csum_path.to_str().unwrap(),
            "--to",
            "9.9.9",
            "--install-path",
            installed_bin.to_str().unwrap(),
            "--yes",
        ])
        .output()
        .unwrap();
    assert!(!bad_up.status.success());
}

#[test]
fn range_rules_distinguish_materialization_from_direct_iteration() {
    let analyze = |src: &str| {
        analyze_source(
            Path::new("allocation.py"),
            Language::Python,
            src,
            &ScanFilter::default(),
        )
    };
    let bad=analyze("a=len(list(range(n)))\nb=sum( list(range(2, n)) )\nfor i in list(range(n)):\n    print(i)\nc=tuple(list(range(n)))");
    for id in ["ES-PY-01", "ES-PY-02", "ES-PY-03", "ES-PY-04"] {
        assert!(has_rule(&bad, id), "{id}");
    }
    let good=analyze("a=len(range(n))\nb=sum(range(n))\nfor i in range(n):\n    pass\nc=tuple(range(n))\n# len(list(range(n)))\ns='sum(list(range(n)))'\nx=obj.len(list(range(n)))\ny=len(list(range(n))[:2])");
    assert!(!good.iter().any(|i| i.rule_id.starts_with("ES-PY-")));
}

#[test]
fn slice_copy_checks_skip_strings_comments_and_owned_results() {
    let analyze = |src: &str| {
        analyze_source(
            Path::new("slice.rs"),
            Language::Rust,
            src,
            &ScanFilter::default(),
        )
    };
    let issues = analyze("x.to_vec().len(); x.to_vec().is_empty(); x . to_vec ( ) . as_slice();");
    for id in ["ES-RS-01", "ES-RS-02", "ES-RS-03"] {
        assert!(has_rule(&issues, id), "{id}");
    }
    let good=analyze("let v=x.to_vec(); v.len(); x.is_empty(); // x.to_vec().len()\nlet docs=\"v.to_vec().as_slice()\"; x.to_vec().into_iter();");
    assert!(!good.iter().any(|i| i.rule_id.starts_with("ES-RS-")));
}

#[test]
fn range_consumers_respect_qualified_calls_and_slices() {
    for (name, id) in [
        ("min", "ES-PY-05"),
        ("max", "ES-PY-06"),
        ("set", "ES-PY-07"),
    ] {
        let src=format!("a={name}(list(range(1, n, 2)))\nb=x.{name}(list(range(n)))\nc={name}(list(range(n))[2:])\nd={name}(range(n))");
        let issues = analyze_source(
            Path::new("values.py"),
            Language::Python,
            &src,
            &ScanFilter::default(),
        );
        assert_eq!(issues.iter().filter(|i| i.rule_id == id).count(), 1);
    }
}
