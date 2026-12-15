pub mod html;
pub mod json;
pub mod markdown;
pub mod sarif;
pub mod terminal;

use crate::cli::OutputFormat;
use crate::model::ScanReport;
use crate::telemetry::EnrichedScanEnvelope;
use anyhow::Result;

pub fn emit_report(report: &ScanReport, format: OutputFormat) -> Result<()> {
    match format {
        OutputFormat::Terminal => {
            terminal::print_terminal_report(report);
            Ok(())
        }
        OutputFormat::Detailed => {
            terminal::print_detailed_report(report);
            Ok(())
        }
        OutputFormat::Compact => {
            terminal::print_compact_report(report);
            Ok(())
        }
        OutputFormat::Json => json::print_json_report(report),
        OutputFormat::Sarif => sarif::print_sarif_report(report),
        OutputFormat::Markdown | OutputFormat::Html => Ok(()),
    }
}

pub fn emit_enriched_report(env: &EnrichedScanEnvelope, format: OutputFormat) -> Result<()> {
    emit_enriched_report_with_options(env, format, false)
}

pub fn emit_enriched_report_with_options(
    env: &EnrichedScanEnvelope,
    format: OutputFormat,
    show_full_carbon: bool,
) -> Result<()> {
    emit_enriched_report_with_top(env, format, show_full_carbon, None)
}

pub fn emit_enriched_report_with_top(
    env: &EnrichedScanEnvelope,
    format: OutputFormat,
    show_full_carbon: bool,
    top_limit: Option<usize>,
) -> Result<()> {
    if env.report.files_scanned == 0 && !matches!(format, OutputFormat::Json | OutputFormat::Sarif)
    {
        println!("Not analyzed — no eligible files");
        return Ok(());
    }
    match format {
        OutputFormat::Json => {
            println!("{}", serde_json::to_string_pretty(env)?);
            Ok(())
        }
        OutputFormat::Markdown => {
            println!("{}", markdown::render_pr_markdown(env));
            Ok(())
        }
        OutputFormat::Terminal => {
            terminal::print_enriched_terminal_report_with_top(
                env,
                false,
                show_full_carbon,
                top_limit,
            );
            Ok(())
        }
        OutputFormat::Detailed => {
            terminal::print_enriched_terminal_report_with_top(
                env,
                true,
                show_full_carbon,
                top_limit,
            );
            Ok(())
        }
        OutputFormat::Compact | OutputFormat::Sarif | OutputFormat::Html => {
            emit_report(&env.report, format)
        }
    }
}
