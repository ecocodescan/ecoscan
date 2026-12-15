use crate::model::ScanReport;
use anyhow::Result;

pub fn print_json_report(report: &ScanReport) -> Result<()> {
    let json = serde_json::to_string_pretty(report)?;
    println!("{json}");
    Ok(())
}
