use crate::engine::common::AnalysisContext;
use regex::Regex;
use std::sync::LazyLock;

static TF_RESOURCE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^\s*resource\s+"([^"]+)"\s+"([^"]+)"\s*\{"#).unwrap());
static TF_OVERSIZED_TYPE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\b(?:instance_type|instance_class|machine_type|vm_size)\s*=\s*"([^"]*(?:xlarge|Standard_D16|Standard_E16|n2-standard-16|n2-standard-32|c2-standard-16)[^"]*)""#)
        .unwrap()
});
static TF_GP2_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)\bvolume_type\s*=\s*"gp2"|\btype\s*=\s*"gp2""#).unwrap());
static TF_HIGH_CARBON_REGION_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\bregion\s*=\s*"(us-east-1|us-east-2|ap-south-1|ap-southeast-1|eastus)""#)
        .unwrap()
});
static TF_X86_SHAPE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)\b(?:instance_type|instance_class)\s*=\s*"((?:t2|t3|m5|m6i|c5|c6i|r5)\.[^"]+)""#,
    )
    .unwrap()
});

pub fn analyze(ctx: &mut AnalysisContext<'_>) {
    let lower_src = ctx.source.to_ascii_lowercase();
    let has_s3_lifecycle_res = lower_src.contains("aws_s3_bucket_lifecycle_configuration")
        || lower_src.contains("lifecycle_rule");
    let has_spot_or_preempt = lower_src.contains("spot")
        || lower_src.contains("preemptible")
        || lower_src.contains("aws_autoscaling_group");
    let has_schedule_or_ttl = lower_src.contains("schedule")
        || lower_src.contains("auto_stop")
        || lower_src.contains("ttl")
        || lower_src.contains("count = var.")
        || lower_src.contains("lifecycle");
    let has_vpc_endpoint = lower_src.contains("aws_vpc_endpoint");
    let has_cw_retention =
        lower_src.contains("retention_in_days") && !lower_src.contains("retention_in_days = 0");
    let has_arm_arch = lower_src.contains("\"arm64\"");
    let has_zero_cw_ret = lower_src.contains("retention_in_days") && lower_src.contains("= 0");
    let has_x86_lambda_arch =
        lower_src.contains("architectures") && lower_src.contains("\"x86_64\"");

    let mut current_res: Option<(String, String, usize)> = None;
    let mut depth = 0isize;
    let line_count = ctx.lines.len();

    for idx in 0..line_count {
        let raw_line = ctx.lines[idx];
        let line_num = idx + 1;
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
            continue;
        }

        if let Some(cap) = TF_RESOURCE_RE.captures(raw_line) {
            let res_type = cap.get(1).unwrap().as_str().to_string();
            let res_name = cap.get(2).unwrap().as_str().to_string();
            let line_lower = res_name.to_ascii_lowercase();

            if ctx.has_rule("TF-02")
                && (res_type.contains("instance")
                    || res_type.contains("virtual_machine")
                    || res_type.contains("db_instance"))
                && (line_lower.contains("dev")
                    || line_lower.contains("staging")
                    || line_lower.contains("sandbox"))
                && !has_schedule_or_ttl
            {
                let m = cap.get(0).unwrap();
                ctx.report(
                    "TF-02",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    format!(
                        "Non-production Terraform compute `{res_type}.{res_name}` lacks auto-stop schedule or TTL guard"
                    ),
                );
            }

            if ctx.has_rule("TF-03")
                && (res_type == "aws_s3_bucket" || res_type == "google_storage_bucket")
                && !has_s3_lifecycle_res
            {
                let m = cap.get(0).unwrap();
                ctx.report(
                    "TF-03",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    format!(
                        "Bucket `{res_type}.{res_name}` omits `lifecycle_rule` / `aws_s3_bucket_lifecycle_configuration` expiration policy"
                    ),
                );
            }

            if ctx.has_rule("AWS-SUS04-LOGS")
                && res_type == "aws_cloudwatch_log_group"
                && !has_cw_retention
                && !has_zero_cw_ret
            {
                let m = cap.get(0).unwrap();
                ctx.report(
                    "AWS-SUS04-LOGS",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    format!(
                        "CloudWatch Log Group `{res_name}` omits finite `retention_in_days` (Checkov CKV_AWS_338)"
                    ),
                );
            }

            if ctx.has_rule("AWS-SUS03-ARM")
                && res_type == "aws_lambda_function"
                && !has_arm_arch
                && !has_x86_lambda_arch
            {
                let m = cap.get(0).unwrap();
                ctx.report(
                    "AWS-SUS03-ARM",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    format!(
                        "Lambda `{res_name}` should target AWS Graviton via `architectures = [\"arm64\"]`"
                    ),
                );
            }

            if ctx.has_rule("AWS-SUS04-NET") && res_type == "aws_nat_gateway" && !has_vpc_endpoint {
                let m = cap.get(0).unwrap();
                ctx.report(
                    "AWS-SUS04-NET",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    format!(
                        "NAT Gateway `{res_name}` without S3/DynamoDB `aws_vpc_endpoint` routes gateway traffic through continuous NAT appliances"
                    ),
                );
            }

            current_res = Some((res_type, res_name, line_num));
            depth = 1;
            continue;
        }

        if depth > 0 {
            let opens = trimmed.chars().filter(|&c| c == '{').count() as isize;
            let closes = trimmed.chars().filter(|&c| c == '}').count() as isize;
            depth += opens - closes;
            if depth <= 0 {
                current_res = None;
                depth = 0;
            }
        }

        if ctx.has_rule("TF-01") {
            if let Some(cap) = TF_OVERSIZED_TYPE_RE.captures(raw_line) {
                let shape = cap.get(1).unwrap().as_str();
                if !has_spot_or_preempt {
                    let m = cap.get(0).unwrap();
                    let label = current_res
                        .as_ref()
                        .map(|(t, n, _)| format!("{t}.{n}"))
                        .unwrap_or_else(|| "resource".to_string());
                    ctx.report(
                        "TF-01",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        format!(
                            "Terraform `{label}` provisions oversized shape `{shape}`; prefer rightsized Graviton/ARM (`t4g`/`m7g`) or Spot capacity"
                        ),
                    );
                }
            }
        }

        if ctx.has_rule("AWS-SUS03-ARM") {
            let line_lower = raw_line.to_ascii_lowercase();
            if line_lower.contains("architectures") && line_lower.contains("\"x86_64\"") {
                if let Some(pos) = line_lower.find("\"x86_64\"") {
                    ctx.report(
                        "AWS-SUS03-ARM",
                        line_num,
                        pos + 1,
                        pos + 9,
                        "Lambda `architectures` targets `x86_64`; switch to `[\"arm64\"]` for AWS Graviton efficiency",
                    );
                }
            }
            if let Some(cap) = TF_X86_SHAPE_RE.captures(raw_line) {
                let shape = cap.get(1).unwrap().as_str();
                let m = cap.get(0).unwrap();
                ctx.report(
                    "AWS-SUS03-ARM",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    format!(
                        "Instance type `{shape}` targets x86_64; evaluate AWS Graviton ARM64 equivalents (`t4g`/`m7g`/`c7g`)"
                    ),
                );
            }
        }

        if ctx.has_rule("AWS-SUS04-LOGS") {
            let line_lower = raw_line.to_ascii_lowercase();
            if line_lower.contains("retention_in_days") && line_lower.contains("= 0") {
                if let Some(pos) = line_lower.find("retention_in_days") {
                    ctx.report(
                        "AWS-SUS04-LOGS",
                        line_num,
                        pos + 1,
                        pos + "retention_in_days".len() + 1,
                        "CloudWatch `retention_in_days = 0` retains logs indefinitely; set a finite retention window (Checkov CKV_AWS_338)",
                    );
                }
            }
        }

        if ctx.has_rule("TF-04") {
            if let Some(m) = TF_GP2_RE.find(raw_line) {
                ctx.report(
                    "TF-04",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "Legacy `gp2` EBS volume detected; upgrade to `gp3` for ~20% better IOPS/Watt provisioning",
                );
            }
            if let Some(cap) = TF_HIGH_CARBON_REGION_RE.captures(raw_line) {
                let reg = cap.get(1).unwrap().as_str();
                let m = cap.get(0).unwrap();
                ctx.report(
                    "TF-04",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    format!(
                        "Provider targets higher-carbon grid region `{reg}`; evaluate clean hydro/nuclear regions (`eu-north-1`, `eu-west-3`, `ca-central-1`)"
                    ),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Language;
    use crate::registry;
    use std::path::Path;

    #[test]
    fn flags_terraform_carbon_and_rightsizing_issues() {
        let src = r#"
provider "aws" {
  region = "us-east-1"
}

resource "aws_instance" "dev_worker" {
  ami           = "ami-0123456"
  instance_type = "m5.2xlarge"
  root_block_device {
    volume_type = "gp2"
  }
}

resource "aws_s3_bucket" "raw_logs" {
  bucket = "acme-raw-logs"
}
"#;
        let rules: Vec<_> = registry::all_rules()
            .iter()
            .filter(|r| r.languages.contains(&Language::Terraform))
            .collect();
        let mut ctx = AnalysisContext::new(Path::new("main.tf"), Language::Terraform, src, rules);
        analyze(&mut ctx);
        let ids: Vec<&str> = ctx.issues.iter().map(|i| i.rule_id.as_str()).collect();
        for expected in ["TF-01", "TF-02", "TF-03", "TF-04"] {
            assert!(ids.contains(&expected), "Missing {expected} in {ids:?}");
        }
    }
}
