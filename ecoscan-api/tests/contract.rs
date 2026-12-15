//! Offline provider invariants in addition to the checked-in YAML drift test.
use ecoscan_api::api::openapi::openapi_3_1_value;
use serde_json::{json, Value};
use std::collections::HashSet;

fn operations(spec: &Value) -> impl Iterator<Item = (&str, &str, &Value)> {
    spec["paths"]
        .as_object()
        .into_iter()
        .flatten()
        .flat_map(|(path, methods)| {
            methods
                .as_object()
                .into_iter()
                .flatten()
                .filter(|(method, _)| {
                    matches!(method.as_str(), "get" | "post" | "put" | "patch" | "delete")
                })
                .map(move |(method, op)| (path.as_str(), method.as_str(), op))
        })
}

#[test]
fn operation_ids_are_unique_and_all_paths_declare_a_success() {
    let spec = openapi_3_1_value();
    let mut ids = HashSet::new();
    for (path, method, op) in operations(&spec) {
        let id = op["operationId"].as_str().unwrap_or_default();
        assert!(!id.is_empty() && ids.insert(id), "{method} {path}");
        assert!(
            op["responses"]
                .as_object()
                .is_some_and(|codes| codes.keys().any(|code| code.starts_with('2'))),
            "{id}"
        );
        for part in path.split('/').filter(|s| s.starts_with('{')) {
            let param = part.trim_matches(['{', '}']);
            assert!(
                op["parameters"].as_array().is_some_and(|params| params
                    .iter()
                    .any(|p| p["in"] == "path" && p["name"] == param && p["required"] == true)),
                "{id} missing {param}"
            );
        }
    }
    assert_eq!(
        ids.len(),
        60,
        "review fixtures and permissions when adding operations"
    );
}

#[test]
fn service_keys_are_only_documented_for_ingest_writes() {
    let spec = openapi_3_1_value();
    for (path, method, op) in operations(&spec) {
        let protected = !matches!(
            path,
            "/health"
                | "/readyz"
                | "/healthz"
                | "/api/v1/auth/recover"
                | "/api/v1/auth/login"
                | "/api/v1/auth/register"
                | "/api/v1/auth/refresh"
                | "/api/v1/auth/logout"
        );
        if !protected {
            continue;
        }
        let auth = if method == "post"
            && matches!(
                path,
                "/api/v1/scan-jobs"
                    | "/api/v1/scans"
                    | "/api/v1/scans/batch"
                    | "/api/v1/integrations/gcp/pubsub"
            ) {
            json!([{"BearerAuth":[]},{"ApiKeyAuth":[]}])
        } else {
            json!([{"BearerAuth":[]}])
        };
        assert_eq!(op["security"], auth, "{method} {path}");
        assert!(op["responses"]["401"].is_object(), "{method} {path}");
    }
}

#[test]
fn every_documented_failure_uses_the_shared_json_error_type() {
    let spec = openapi_3_1_value();
    for (path, method, op) in operations(&spec) {
        for (code, response) in op["responses"].as_object().into_iter().flatten() {
            if code.starts_with(['4', '5']) {
                assert_eq!(
                    response["content"]["application/json"]["schema"]["$ref"],
                    "#/components/schemas/ErrorResponse",
                    "{method} {path} {code}"
                );
            }
        }
    }
}

#[test]
fn scan_contract_bounds_match_ingestion_limits() {
    let schemas = &openapi_3_1_value()["components"]["schemas"];
    let batch = &schemas["BatchScanRequest"]["properties"]["scans"];
    assert_eq!(batch["minItems"], 1);
    assert_eq!(batch["maxItems"], 100);
    let scan = &schemas["IngestScanRequest"]["properties"];
    assert_eq!(scan["findings"]["maxItems"], 10000);
    assert_eq!(scan["ecoScore"]["maximum"], 100);
    assert_eq!(scan["methodologyVersion"]["pattern"], "^ecoscan-1$");
    let model = &schemas["CarbonModel"]["properties"];
    assert_eq!(model["annualRequests"]["minimum"], 1);
    assert_eq!(model["pue"]["minimum"], 1);
    assert_eq!(model["pue"]["maximum"], 10);
}

#[test]
fn queued_receipt_and_scan_links_target_real_operations() {
    let spec = openapi_3_1_value();
    let ids: HashSet<_> = operations(&spec)
        .filter_map(|(_, _, op)| op["operationId"].as_str())
        .collect();
    let mut count = 0;
    for (_, _, op) in operations(&spec) {
        for response in op["responses"]
            .as_object()
            .into_iter()
            .flat_map(|r| r.values())
        {
            for link in response["links"]
                .as_object()
                .into_iter()
                .flat_map(|r| r.values())
            {
                assert!(link["operationId"]
                    .as_str()
                    .is_some_and(|id| ids.contains(id)));
                count += 1;
            }
        }
    }
    assert!(count >= 4);
    assert!(spec["paths"]["/api/v1/scan-jobs"]["post"]["responses"]["202"].is_object());
}
