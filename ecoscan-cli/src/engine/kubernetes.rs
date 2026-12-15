use crate::engine::common::{find_substring_col, AnalysisContext};
use yaml_rust2::{Yaml, YamlLoader};

pub fn analyze(ctx: &mut AnalysisContext<'_>) {
    let Ok(docs) = YamlLoader::load_from_str(ctx.source) else {
        return;
    };

    for doc in docs {
        let Some(kind) = doc["kind"].as_str() else {
            continue;
        };
        if ctx.has_rule("AWS-SUS02-K8S")
            && matches!(kind, "Deployment" | "StatefulSet")
            && doc["spec"]["replicas"].as_i64().unwrap_or(1) >= 2
        {
            let lower_src = ctx.source.to_ascii_lowercase();
            let has_autoscaling =
                lower_src.contains("horizontalpodautoscaler") || lower_src.contains("scaledobject");
            let has_arm = lower_src.contains("arm64");
            if !has_autoscaling || !has_arm {
                let (l, c, e) = find_yaml_key_line(ctx, "replicas");
                ctx.report(
                    "AWS-SUS02-K8S",
                    l,
                    c,
                    e,
                    format!("{kind} specifies multiple static replicas without HPA/KEDA autoscaling and ARM64 scheduling hints"),
                );
            }
        }
        let containers = match kind {
            "Deployment" | "StatefulSet" | "DaemonSet" | "ReplicaSet" => {
                doc["spec"]["template"]["spec"]["containers"].as_vec()
            }
            "Pod" => doc["spec"]["containers"].as_vec(),
            "CronJob" => {
                doc["spec"]["jobTemplate"]["spec"]["template"]["spec"]["containers"].as_vec()
            }
            _ => None,
        };

        let Some(containers) = containers else {
            continue;
        };

        for container in containers {
            let cname = container["name"].as_str().unwrap_or("unnamed");
            let (line, col, end_col) = find_container_line(ctx, cname);

            if ctx.has_rule("GCI1024") {
                let has_liveness = !container["livenessProbe"].is_badvalue();
                let has_readiness = !container["readinessProbe"].is_badvalue();
                if !(has_liveness && has_readiness) {
                    let missing = match (has_liveness, has_readiness) {
                        (false, false) => "both `livenessProbe` and `readinessProbe`",
                        (false, true) => "`livenessProbe`",
                        (true, false) => "`readinessProbe`",
                        (true, true) => unreachable!(),
                    };
                    ctx.report(
                        "GCI1024",
                        line,
                        col,
                        end_col,
                        format!("Kubernetes {kind} container `{cname}` is missing {missing}"),
                    );
                }
            }

            if ctx.has_rule("GSF-06") {
                let res = &container["resources"];
                let has_req = !res["requests"]["cpu"].is_badvalue()
                    && !res["requests"]["memory"].is_badvalue();
                let has_lim = !res["limits"]["memory"].is_badvalue();
                if res.is_badvalue() || !has_req || !has_lim {
                    ctx.report(
                        "GSF-06",
                        line,
                        col,
                        end_col,
                        format!(
                            "Kubernetes container `{cname}` lacks explicit `resources.requests` (cpu/memory) and `limits.memory` for right-sizing"
                        ),
                    );
                }
            }

            if ctx.has_rule("GMT-02") {
                if let Some(img) = container["image"].as_str() {
                    if is_unpinned_container_image(img) {
                        ctx.report(
                            "GMT-02",
                            line,
                            col,
                            end_col,
                            format!("Container `{cname}` uses unpinned/`:latest` image `{img}`"),
                        );
                    }
                }
            }
        }
    }

    // Also inspect Docker Compose / GMT usage_scenario.yml `services:` manifests
    if ctx.has_rule("GMT-02") {
        if let Ok(docs) = YamlLoader::load_from_str(ctx.source) {
            for doc in docs {
                let Some(services) = doc["services"].as_hash() else {
                    continue;
                };
                for (svc_key, svc) in services {
                    let svc_name = svc_key.as_str().unwrap_or("service");
                    let (line, col, end_col) = find_yaml_key_line(ctx, svc_name);
                    if let Some(img) = svc["image"].as_str() {
                        if is_unpinned_container_image(img) {
                            ctx.report(
                                "GMT-02",
                                line,
                                col,
                                end_col,
                                format!("Service `{svc_name}` image `{img}` should pin an immutable version tag"),
                            );
                        }
                    }
                    if svc["healthcheck"].is_badvalue() && svc["build"].is_badvalue() {
                        ctx.report(
                            "GMT-02",
                            line,
                            col,
                            end_col,
                            format!("Service `{svc_name}` omits `healthcheck` for deterministic readiness measurement"),
                        );
                    }
                    let has_mem_limit = !svc["mem_limit"].is_badvalue()
                        || !svc["deploy"]["resources"]["limits"]["memory"].is_badvalue();
                    if !has_mem_limit {
                        ctx.report(
                            "GMT-02",
                            line,
                            col,
                            end_col,
                            format!("Service `{svc_name}` lacks memory limits (`mem_limit` or `deploy.resources.limits.memory`)"),
                        );
                    }
                }
            }
        }
    }

    analyze_ci_workflows(ctx);
    analyze_helm_values(ctx);
}

fn analyze_ci_workflows(ctx: &mut AnalysisContext<'_>) {
    let path_str = ctx
        .file
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase();
    let lower = ctx.source.to_ascii_lowercase();
    let is_gha = path_str.contains(".github/workflows/")
        || (lower.contains("\njobs:") && (lower.contains("runs-on:") || lower.contains("\non:")));
    let is_gitlab = path_str.ends_with(".gitlab-ci.yml") || path_str.ends_with(".gitlab-ci.yaml");
    if !is_gha && !is_gitlab {
        return;
    }

    if ctx.has_rule("CI-01") {
        let has_cancel = if is_gha {
            lower.contains("concurrency:") && lower.contains("cancel-in-progress:")
        } else {
            lower.contains("interruptible: true")
        };
        if !has_cancel {
            let (l, c, e) = find_yaml_key_line(ctx, "jobs");
            ctx.report(
                "CI-01",
                l,
                c,
                e,
                "CI workflow omits `concurrency: cancel-in-progress: true` (or GitLab `interruptible: true`); superseded runs waste compute",
            );
        }
    }

    if ctx.has_rule("CI-02") {
        let has_setup_action = lower.contains("actions/setup-node")
            || lower.contains("actions/setup-python")
            || lower.contains("actions/setup-java")
            || lower.contains("actions/setup-go")
            || lower.contains("dtolnay/rust-toolchain");
        let has_cache = lower.contains("cache:")
            || lower.contains("actions/cache")
            || lower.contains("rust-cache")
            || lower.contains("Swatinem/rust-cache".to_ascii_lowercase().as_str());
        if has_setup_action && !has_cache {
            let (l, c, e) = find_yaml_key_line(ctx, "uses");
            ctx.report(
                "CI-02",
                l,
                c,
                e,
                "CI toolchain setup lacks dependency/build caching (`cache:` or `Swatinem/rust-cache`)",
            );
        }
    }

    if ctx.has_rule("CI-03") && is_gha {
        let triggers_push_or_pr = lower.contains("push:") || lower.contains("pull_request:");
        let has_path_filter =
            lower.contains("paths-ignore:") || lower.contains("paths:") || lower.contains("tags:");
        if triggers_push_or_pr && !has_path_filter {
            let (l, c, e) = find_yaml_key_line(ctx, "on");
            ctx.report(
                "CI-03",
                l,
                c,
                e,
                "GitHub Actions workflow triggers on push/PR without `paths-ignore` (e.g. skipping `**.md` docs commits)",
            );
        }
    }
}

fn analyze_helm_values(ctx: &mut AnalysisContext<'_>) {
    if !ctx.has_rule("HELM-01") {
        return;
    }
    let Ok(docs) = YamlLoader::load_from_str(ctx.source) else {
        return;
    };
    for doc in docs {
        if let Some(replicas) = doc["replicaCount"].as_i64() {
            let autoscaling = doc["autoscaling"]["enabled"].as_bool().unwrap_or(false);
            let has_limits = !doc["resources"]["limits"].is_badvalue()
                && doc["resources"]["limits"]
                    .as_hash()
                    .is_some_and(|h| !h.is_empty());
            if replicas >= 2 && (!autoscaling || !has_limits) {
                let (l, c, e) = find_yaml_key_line(ctx, "replicaCount");
                ctx.report(
                    "HELM-01",
                    l,
                    c,
                    e,
                    format!(
                        "Helm `replicaCount: {replicas}` lacks `autoscaling.enabled: true` or non-empty `resources.limits`"
                    ),
                );
            }
        }
    }
}

fn is_unpinned_container_image(image: &str) -> bool {
    let lower = image.to_ascii_lowercase();
    if lower.contains("@sha256:") || lower.starts_with('$') {
        return false;
    }
    match lower.rsplit_once(':') {
        Some((_, tag)) => tag == "latest",
        None => true,
    }
}

fn find_yaml_key_line(ctx: &AnalysisContext<'_>, key: &str) -> (usize, usize, usize) {
    let prefix = format!("{key}:");
    for (idx, line) in ctx.lines.iter().enumerate() {
        if line.trim_start().starts_with(&prefix) {
            let (col, end_col) = find_substring_col(line, key);
            return (idx + 1, col, end_col);
        }
    }
    (1, 1, 10)
}

fn find_container_line(ctx: &AnalysisContext<'_>, cname: &str) -> (usize, usize, usize) {
    let mut after_containers = false;
    let mut containers_pos = None;

    for (idx, line) in ctx.lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with("containers:") {
            after_containers = true;
            if containers_pos.is_none() {
                let (col, end_col) = find_substring_col(line, "containers:");
                containers_pos = Some((idx + 1, col, end_col));
            }
            continue;
        }
        if after_containers {
            let without_dash = trimmed.trim_start_matches('-').trim();
            if let Some(rest) = without_dash.strip_prefix("name:") {
                let val = rest.trim().trim_matches(|c| c == '"' || c == '\'');
                if val == cname {
                    let (col, end_col) = find_substring_col(line, cname);
                    return (idx + 1, col, end_col);
                }
            }
        }
    }
    containers_pos.unwrap_or((1, 1, 10))
}

#[allow(dead_code)]
fn _check_yaml_type(_: &Yaml) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Language, RuleMetadata};
    use crate::registry::all_rules;
    use std::path::Path;

    #[test]
    fn flags_kubernetes_and_compose_green_rules() {
        let k8s = "\
apiVersion: apps/v1
kind: Deployment
spec:
  template:
    spec:
      containers:
        - name: api
          image: myapp:latest
";
        let rules: Vec<&'static RuleMetadata> = all_rules()
            .iter()
            .filter(|r| r.languages.contains(&Language::Kubernetes))
            .collect();
        let mut ctx = AnalysisContext::new(
            Path::new("deploy.yaml"),
            Language::Kubernetes,
            k8s,
            rules.clone(),
        );
        analyze(&mut ctx);
        let ids: Vec<&str> = ctx.issues.iter().map(|i| i.rule_id.as_str()).collect();
        assert!(ids.contains(&"GCI1024"));
        assert!(ids.contains(&"GSF-06"));
        assert!(ids.contains(&"GMT-02"));

        let compose = "\
services:
  web:
    image: nginx:latest
";
        let mut cctx = AnalysisContext::new(
            Path::new("docker-compose.yml"),
            Language::Kubernetes,
            compose,
            rules,
        );
        analyze(&mut cctx);
        assert!(cctx.issues.iter().any(|i| i.rule_id == "GMT-02"));

        let gha = "\
on:
  push:
    branches: [main]
jobs:
  build:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/setup-node@v4
";
        let mut gha_ctx = AnalysisContext::new(
            Path::new(".github/workflows/ci.yml"),
            Language::Kubernetes,
            gha,
            all_rules()
                .iter()
                .filter(|r| r.languages.contains(&Language::Kubernetes))
                .collect(),
        );
        analyze(&mut gha_ctx);
        let gha_ids: Vec<&str> = gha_ctx.issues.iter().map(|i| i.rule_id.as_str()).collect();
        for expected in ["CI-01", "CI-02", "CI-03"] {
            assert!(
                gha_ids.contains(&expected),
                "Missing {expected} in {gha_ids:?}"
            );
        }

        let helm = "\
replicaCount: 3
autoscaling:
  enabled: false
resources: {}
";
        let mut helm_ctx = AnalysisContext::new(
            Path::new("values.yaml"),
            Language::Kubernetes,
            helm,
            all_rules()
                .iter()
                .filter(|r| r.languages.contains(&Language::Kubernetes))
                .collect(),
        );
        analyze(&mut helm_ctx);
        assert!(helm_ctx.issues.iter().any(|i| i.rule_id == "HELM-01"));
    }
}
