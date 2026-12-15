//! Explicitly requested performance run. Avoid creating a large workspace in routine CI.
use ecoscan::scanner::{run_scan_with_cache, ScanOptions, ScanScope};
use std::{fs, time::Instant};
#[test]
#[ignore = "generates up to 100,000 temporary source files"]
fn workspace_scale() {
    let dir = tempfile::tempdir().unwrap();
    let opts = ScanOptions {
        root: dir.path().to_owned(),
        filter: Default::default(),
        exclude_globs: vec![],
        respect_ignore: false,
        threads: Some(4),
    };
    let mut prev = 0;
    for size in [1_000, 10_000, 100_000] {
        for i in prev..size {
            let group = dir.path().join(format!("pkg-{}", i / 1000));
            if i % 1000 == 0 {
                fs::create_dir(&group).unwrap();
            }
            fs::write(
                group.join(format!("file-{i}.rs")),
                format!("pub fn value_{i}(x:usize)->usize{{ x + 1 }}\n"),
            )
            .unwrap();
        }
        prev = size;
        let start = Instant::now();
        let (report, _) = run_scan_with_cache(&opts, &ScanScope::Full, None).unwrap();
        println!("{size} files in {:?}", start.elapsed());
        assert_eq!(report.files_scanned, size);
        assert_eq!(report.coverage.percent, 100.);
        // Every generated module is deliberately unreferenced.
        assert_eq!(report.issues.len(), size);
        assert!(report.issues.iter().all(|item| item.rule_id == "GMT-04"));
    }
}
