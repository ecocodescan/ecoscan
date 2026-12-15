//! OpenAPI metadata for the operational resources. Body schemas derive from the
//! same Serde types used by handlers. Live controls exercise every registered path.
use super::*;
use utoipa::PartialSchema;
const ROUTES: &[(&str, &str, &str, &str, &str)] = &[
    (
        "post",
        "scan-jobs",
        "submitJob",
        "IngestScanRequest",
        "jobId state scanId",
    ),
    (
        "get",
        "scan-jobs/{jobId}",
        "jobStatus",
        "",
        "jobId state scanId attempts result",
    ),
    (
        "delete",
        "auth/api-keys/{keyId}",
        "revokeKey",
        "",
        "id isActive",
    ),
    (
        "post",
        "auth/api-keys/{keyId}/rotate",
        "rotateKey",
        "",
        "id keyPrefix apiKey",
    ),
    ("get", "scan-jobs", "recentJobs", "", "jobs"),
    ("get", "leaderboard/challenge", "challenge", "", "items"),
    ("get", "findings", "listFindings", "", "items nextAfter"),
    (
        "get",
        "findings/summary",
        "findingSummary",
        "",
        "total open resolved excepted",
    ),
    (
        "get",
        "findings/{findingId}",
        "findingDetail",
        "",
        "id status revision fingerprint ruleId repository",
    ),
    (
        "patch",
        "findings/{findingId}",
        "reviewFinding",
        "Review",
        "id revision",
    ),
    (
        "get",
        "findings/{findingId}/history",
        "findingHistory",
        "",
        "items nextAfter",
    ),
    (
        "get",
        "repositories/health",
        "repositoryHealth",
        "",
        "items nextAfter",
    ),
    (
        "get",
        "repositories/stale",
        "staleRepositories",
        "",
        "items nextAfter",
    ),
    (
        "get",
        "repositories/unscanned",
        "unscannedRepositories",
        "",
        "items nextAfter",
    ),
    (
        "get",
        "repositories/coverage",
        "repositoryCoverage",
        "",
        "total scanned unscanned coveragePercentage",
    ),
    (
        "get",
        "repositories/branches",
        "repositoryBranches",
        "",
        "items nextAfter",
    ),
    (
        "get",
        "scans/{scanUuid}/findings",
        "scanFindings",
        "",
        "items nextAfter",
    ),
    (
        "get",
        "scans/{scanUuid}/comparison",
        "scanComparison",
        "",
        "previousScanUuid regression",
    ),
    (
        "get",
        "scans/{scanUuid}/sci",
        "scanSci",
        "",
        "model provenance sciGPer1kReq",
    ),
    (
        "get",
        "measurements",
        "listMeasurements",
        "",
        "items nextAfter",
    ),
    (
        "post",
        "measurements",
        "recordMeasurement",
        "Sample",
        "id sourceId breakdown",
    ),
    (
        "post",
        "carbon/estimate",
        "estimateCarbon",
        "Sample",
        "operationalG embodiedG sciGPer1kReq",
    ),
    (
        "post",
        "carbon/compare",
        "compareCarbon",
        "Scenario",
        "baseline candidate deltaGPer1kReq",
    ),
    (
        "get",
        "carbon/regions",
        "carbonRegions",
        "",
        "provider regions",
    ),
    ("get", "policies", "effectivePolicy", "", "config"),
    (
        "put",
        "policies",
        "savePolicy",
        "Policy",
        "minScore maxSci maxEdr",
    ),
    ("get", "targets", "getTarget", "", "config"),
    (
        "put",
        "targets",
        "saveTarget",
        "Target",
        "annualKg annualKwh",
    ),
    (
        "get",
        "targets/progress",
        "targetProgress",
        "",
        "target remainingKg remainingKwh",
    ),
    ("get", "rules", "getRules", "", "config"),
    ("put", "rules", "saveRules", "Pack", "version ruleIds"),
];
fn response(fields: &str) -> Value {
    let mut properties = json!({});
    for name in fields.split_whitespace() {
        properties[name] = match name {
            "items" => {
                json!({"type":"array","items":{"type":"object","required":["id"],"properties":{"id":{"type":"integer"}}}})
            }
            "jobs" => {
                json!({"type":"array","items":{"type":"object","required":["jobId","state"],"properties":{
                    "jobId":{"type":"string","format":"uuid"},"state":{"type":"string"}
                }}})
            }
            "regions" => {
                json!({"type":"array","items":{"$ref":"#/components/schemas/GcpRegionProfile"}})
            }
            "ruleIds" => json!({"type":"array","items":{"type":"string"}}),
            "previousScanUuid" => json!({"type":["string","null"]}),
            "jobId" | "scanId" | "sourceId" => json!({"type":"string","format":"uuid"}),
            "id" if fields.contains("keyPrefix") || fields.contains("isActive") => {
                json!({"type":"string","format":"uuid"})
            }
            "revision" | "id" | "attempts" | "total" | "scanned" | "unscanned" | "open"
            | "resolved" | "excepted" => json!({"type":"integer"}),
            "nextAfter" => json!({"type":["integer","null"]}),
            "state" => json!({"type":"string","enum":["queued","completed","failed"]}),
            "isActive" | "regression" => json!({"type":"boolean"}),
            "coveragePercentage" | "remainingKg" | "remainingKwh" | "sciGPer1kReq" => {
                json!({"type":["number","null"]})
            }
            "annualKwh" | "annualKg" | "minScore" | "maxSci" | "maxEdr" | "operationalG"
            | "embodiedG" | "deltaGPer1kReq" => json!({"type":"number"}),
            "target" | "model" | "provenance" | "config" | "result" => {
                json!({"type":["object","null"]})
            }
            "candidate" | "baseline" | "breakdown" => json!({"type":"object"}),
            _ => json!({"type":"string"}),
        };
    }
    if fields.starts_with("total scanned ") {
        properties["modeled"] = json!({"type":"integer"});
    }
    if fields.contains("fingerprint ruleId") {
        properties["evidence"] = json!({"type":["object","null"]});
    }
    if fields.starts_with("model provenance") {
        properties["scannerVersion"] = json!({"type":"string"});
    }
    json!({"type":"object","required":fields.split_whitespace().collect::<Vec<_>>(),"properties":properties})
}
pub fn extend(doc: &mut Value) {
    for (name, schema) in [
        ("Sample", Sample::schema()),
        ("Scenario", Scenario::schema()),
        ("Review", Review::schema()),
        ("Pack", Pack::schema()),
        ("Target", Target::schema()),
        ("Policy", Policy::schema()),
    ] {
        doc["components"]["schemas"][name] = json!(schema);
    }
    for &(method, path, id, input, fields) in ROUTES {
        let mut params = vec![];
        for part in path.split('/').filter(|x| x.starts_with('{')) {
            let name = part.trim_matches(['{', '}']);
            let schema = if name == "findingId" {
                json!({"type":"integer","minimum":1})
            } else {
                json!({"type":"string","format":"uuid"})
            };
            params.push(json!({"name":name,"in":"path","required":true,"schema":schema}));
        }
        if fields.starts_with("items") && id != "challenge" {
            for (name, max, min) in [("limit", 200_i64, 1), ("after", i64::MAX, 0)] {
                params.push(json!({"name":name,"in":"query","schema":{"type":"integer","minimum":min,"maximum":max}}));
            }
        }
        if id == "challenge" {
            params.push(json!({"name":"category","in":"query","schema":{"type":"string","enum":["score","sci","coverage","remediation","energy","carbon","improvement"]}}));
        }
        if matches!(id, "repositoryHealth" | "staleRepositories" | "challenge") {
            params.push(json!({"name":"days","in":"query","schema":{"type":"integer","minimum":1,"maximum":3650}}));
        }
        if matches!(
            id,
            "listFindings"
                | "repositoryHealth"
                | "staleRepositories"
                | "unscannedRepositories"
                | "repositoryBranches"
                | "listMeasurements"
                | "effectivePolicy"
        ) {
            params.push(json!({"name":"repo","in":"query","required":id=="repositoryBranches","schema":{"type":"string","minLength":1,"maxLength":200,"pattern":"^[A-Za-z0-9._/@+-]+$"}}));
        }
        if id == "listFindings" {
            for (name, max) in [
                ("severity", 16),
                ("status", 24),
                ("assignee", 160),
                ("search", 120),
            ] {
                params.push(json!({"name":name,"in":"query","schema":{"type":"string","minLength":1,"maxLength":max,"pattern":"^[A-Za-z0-9._/@+-]+$"}}));
            }
        }
        let mut op = json!({"tags":["Fleet"],"operationId":id,"security":[{"BearerAuth":[]}],"parameters":params,"responses":{}});
        let success = if id == "submitJob" { "202" } else { "200" };
        if id == "submitJob" {
            op["security"] = json!([{"BearerAuth":[]},{"ApiKeyAuth":[]}]);
        }
        if !input.is_empty() {
            op["requestBody"] = json!({"required":true,"content":{"application/json":{"schema":{"$ref":format!("#/components/schemas/{input}")}}}});
        }
        op["responses"][success] =
            json!({"description":id,"content":{"application/json":{"schema":response(fields)}}});
        doc["paths"][format!("/api/v1/{path}")][method] = op;
    }
    doc["paths"]["/api/v1/scan-jobs"]["post"]["responses"]["202"]["links"] = json!({
        "job":{"operationId":"jobStatus","parameters":{"jobId":"$response.body#/jobId"}}});
    doc["paths"]["/api/v1/scans"]["post"]["responses"]["201"]["links"] = json!({
        "findings":{"operationId":"scanFindings","parameters":{"scanUuid":"$response.body#/scanUuid"}},
        "sci":{"operationId":"scanSci","parameters":{"scanUuid":"$response.body#/scanUuid"}},
        "comparison":{"operationId":"scanComparison","parameters":{"scanUuid":"$response.body#/scanUuid"}}});
    if let Some(paths) = doc["paths"].as_object_mut() {
        for (path, methods) in paths {
            for op in methods
                .as_object_mut()
                .into_iter()
                .flat_map(|m| m.values_mut())
            {
                for code in [
                    "400", "401", "403", "404", "408", "409", "413", "415", "422", "429", "503",
                ] {
                    if op["responses"][code].is_null()
                        && (op["tags"][0] == "Fleet"
                            || matches!(code, "408" | "413" | "429" | "503"))
                    {
                        op["responses"][code] = json!({"description":StatusCode::from_bytes(code.as_bytes()).ok().and_then(|s|s.canonical_reason()),"content":{"application/json":{"schema":{"$ref":"#/components/schemas/ErrorResponse"}}}});
                    }
                }
                if path.ends_with("/regions") {
                    op["responses"]["304"] = json!({"description":"Catalog unchanged"});
                }
            }
        }
    }
}
