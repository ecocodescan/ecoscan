//! Offline inventory of supplied YAML, including rendered Helm releases.
//! Do not execute templates, resolve environment variables or print service secrets.
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;
use yaml_rust2::{Yaml, YamlLoader};

#[derive(Clone, Eq, PartialEq, Ord, PartialOrd, serde::Serialize)]
struct Target {
    namespace: Option<String>,
    kind: String,
    name: String,
}

fn target(doc: &Yaml) -> Option<Target> {
    let kind = doc["kind"].as_str()?;
    let (kind, name) = match kind {
        "Deployment" | "StatefulSet" | "ReplicaSet" => (kind, doc["metadata"]["name"].as_str()?),
        "HorizontalPodAutoscaler" | "ScaledObject" => {
            let reference = &doc["spec"]["scaleTargetRef"];
            let kind = match reference["kind"].as_str() {
                Some(value) => value,
                None if kind == "ScaledObject" => "Deployment", // KEDA API default
                None => return None,
            };
            (kind, reference["name"].as_str()?)
        }
        _ => return None,
    };
    Some(Target {
        namespace: doc["metadata"]["namespace"].as_str().map(str::to_owned),
        kind: kind.to_owned(),
        name: name.to_owned(),
    })
}

pub(crate) fn has_controller(workload: &Yaml, docs: &[Yaml]) -> bool {
    let Some(id) = target(workload) else {
        return false;
    };
    docs.iter().any(|doc| {
        matches!(
            doc["kind"].as_str(),
            Some("HorizontalPodAutoscaler" | "ScaledObject")
        ) && target(doc).as_ref() == Some(&id)
    })
}

fn controller(doc: &Yaml, file: &str) -> Value {
    let spec = &doc["spec"];
    let keda = doc["kind"].as_str() == Some("ScaledObject");
    let (min, max, behavior) = if keda {
        (
            &spec["minReplicaCount"],
            &spec["maxReplicaCount"],
            &spec["advanced"]["horizontalPodAutoscalerConfig"]["behavior"],
        )
    } else {
        (
            &spec["minReplicas"],
            &spec["maxReplicas"],
            &spec["behavior"],
        )
    };
    let down = &behavior["scaleDown"];
    let cpu = spec["metrics"]
        .as_vec()
        .and_then(|metrics| {
            metrics.iter().find_map(|m| {
                let resource = &m["resource"];
                (resource["name"].as_str() == Some("cpu"))
                    .then(|| resource["target"]["averageUtilization"].as_i64())
                    .flatten()
            })
        })
        .or_else(|| spec["targetCPUUtilizationPercentage"].as_i64());
    json!({
        "file":file, "kind":doc["kind"].as_str(), "name":doc["metadata"]["name"].as_str(),
        "min":min.as_i64(), "max":max.as_i64(),
        "cpu_request_target_percent":cpu,
        "downscale_policy":down["selectPolicy"].as_str(),
        "stabilization_seconds":down["stabilizationWindowSeconds"].as_i64(),
        "keda_cooldown_seconds":spec["cooldownPeriod"].as_i64(),
        "current_snapshot":doc["status"]["currentReplicas"].as_i64(),
        "desired_snapshot":doc["status"]["desiredReplicas"].as_i64()
    })
}

#[derive(Default, serde::Serialize)]
struct Resources {
    workloads: Vec<Value>,
    controllers: Vec<Value>,
}

#[derive(Default)]
struct Inventory {
    targets: BTreeMap<Target, Resources>,
    compose: Vec<Value>,
    values: Vec<Value>,
}

impl Inventory {
    fn add(&mut self, doc: &Yaml, file: &str) -> Result<()> {
        match doc["kind"].as_str() {
            Some("List" | "DeploymentList" | "StatefulSetList" | "HorizontalPodAutoscalerList") => {
                for item in doc["items"].as_vec().context("Missing List items")? {
                    self.add(item, file)?;
                }
            }
            Some(
                kind @ ("Deployment"
                | "StatefulSet"
                | "ReplicaSet"
                | "HorizontalPodAutoscaler"
                | "ScaledObject"),
            ) => {
                let key = target(doc).context("Missing workload or scale target name or kind")?;
                let group = self.targets.entry(key).or_default();
                if matches!(kind, "HorizontalPodAutoscaler" | "ScaledObject") {
                    group.controllers.push(controller(doc, file));
                } else {
                    group.workloads.push(json!({
                        "file":file, "declared_replicas":doc["spec"]["replicas"].as_i64(),
                        "actual_snapshot":doc["status"]["replicas"].as_i64(),
                        "ready_snapshot":doc["status"]["readyReplicas"].as_i64()
                    }));
                }
            }
            None => self.add_services(doc, file),
            _ => {}
        }
        Ok(())
    }

    fn add_services(&mut self, doc: &Yaml, file: &str) {
        if let Some(services) = doc["services"].as_hash() {
            for (name, service) in services {
                self.compose.push(json!({
                    "file":file, "service":name.as_str(),
                    "fixed_container_name":!service["container_name"].is_badvalue()
                        && !matches!(service["container_name"], Yaml::Null),
                    "scale":service["scale"].as_i64(),
                    "deploy_replicas":service["deploy"]["replicas"].as_i64()
                }));
            }
        }
        if !doc["replicaCount"].is_badvalue() || !doc["autoscaling"].is_badvalue() {
            self.values.push(json!({
                "file":file, "replicas":doc["replicaCount"].as_i64(),
                "enabled":doc["autoscaling"]["enabled"].as_bool(),
                "min":doc["autoscaling"]["minReplicas"].as_i64(),
                "max":doc["autoscaling"]["maxReplicas"].as_i64()
            }));
        }
    }

    fn read(&mut self, path: &std::path::Path) -> Result<()> {
        let source = std::fs::read_to_string(path)?;
        let docs =
            YamlLoader::load_from_str(&source).context("Supply rendered YAML for templates")?;
        for doc in docs {
            self.add(&doc, &path.to_string_lossy())?;
        }
        Ok(())
    }
}

pub fn inspect(files: &[PathBuf]) -> Result<Value> {
    let mut inventory = Inventory::default();
    for file in files {
        inventory
            .read(file)
            .with_context(|| format!("Reading {}", file.display()))?;
    }
    ensure!(
        !inventory.targets.is_empty()
            || !inventory.compose.is_empty()
            || !inventory.values.is_empty(),
        "No supported workloads or policies. Supply rendered resources or Compose service files"
    );
    let targets: Vec<_> = inventory
        .targets
        .into_iter()
        .map(|(id, resources)| {
            let binding = match (resources.workloads.len(), resources.controllers.len()) {
                (0, _) => "target missing in supplied files",
                (_, 0) => "no matching controller in supplied files",
                (1, 1) => "matched in supplied files",
                _ => "multiple declarations, review effective configuration",
            };
            json!({"target":id, "binding":binding, "resources":resources})
        })
        .collect();
    Ok(json!({
        "basis":"Supplied YAML only. Null means unspecified or unavailable. Use measure --operations for observed changes.",
        "kubernetes": targets, "compose":inventory.compose, "values_hints":inventory.values
    }))
}
