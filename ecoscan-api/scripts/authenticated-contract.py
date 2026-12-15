"""Schemathesis fixtures for the isolated Podman stack. No production secrets."""
import base64
import json
import os
import secrets
import time
import uuid
from datetime import datetime, timedelta, timezone

import requests
import schemathesis

URL = "https://ecoscan-api:8443/api/v1/"
RUN = os.environ["CONTRACT_RUN"]
TENANT = "contract-" + RUN
LOGIN = {"email": RUN + "@example.org", "password": secrets.token_hex(20) + "Ab5!"}
PUBLIC = {"recoverPassword","register", "login", "refreshSession", "logout", "getHealth", "getHealthz", "getReadyz"}


def post(path, payload, headers=None):
    response = requests.post(URL + path, json=payload, headers=headers,
                             verify="/contracts/ca.crt", timeout=15)
    if response.status_code == 429:
        time.sleep(int(response.headers["Retry-After"]))
        response = requests.post(URL + path, json=payload, headers=headers, verify="/contracts/ca.crt", timeout=15)
    response.raise_for_status()
    return response


user = {**LOGIN, "fullName": "Contract Tester", "role": "Developer", "organization": TENANT}
owner = post("auth/register", {**user, "invitationCode": os.environ.pop("CONTRACT_CODE")}).json()
assert owner["role"] == "org_admin"
auth = {"Authorization": "Bearer " + owner["accessToken"]}
target_email="recover-"+LOGIN["email"]
def account(action):
    return {"action":action,"email":target_email,"role":"developer"}
invite=post("auth/accounts",account("invite"),auth).json()["code"]
post("auth/register",{**user,"email":target_email,"invitationCode":invite})
def recovery():
    return {"email":target_email,"password":secrets.token_hex(20)+"Ax1!",
            "code":post("auth/accounts",account("recover"),auth).json()["code"]}
team = {"name": "Contracts", "lead": "QA", "confluenceUrl": "",
        "languages": ["Rust"], "members": [], "repos": []}
team_id = post("teams", team, auth).json()["id"]
scan = {"organization": TENANT, "team": "Measurements", "repository": TENANT + "/service",
        "language": "Rust", "gitBranch": "main", "filesScanned": 3, "linesScanned": 60,
        "durationMs": 15, "ecoScore": 88, "findings": []}
scan["findings"] = [{"ruleId": "GREEN1", "ruleName": "Cache results", "filePath": "lib.rs",
    "line": 1, "column": 1, "severity": "LOW", "suggestedFix": "Use a cache"}]
scan_uuid = post("scans", scan, auth).json()["scanUuid"]
session = post("auth/login", LOGIN).json()["sessionId"]
job_id = post("scan-jobs", {**scan, "scanId": str(uuid.uuid4()), "gitBranch":"develop"}, auth).json()["jobId"]
review_repo = TENANT + "/review-only"
post("scans", {**scan, "repository": review_repo}, auth)
finding = requests.get(URL + "findings", params={"repo": review_repo}, headers=auth,
                       verify="/contracts/ca.crt", timeout=15).json()["items"][0]


def review_state():
    response = requests.get(URL + "findings/" + str(finding["id"]), headers=auth,
                            verify="/contracts/ca.crt", timeout=15)
    response.raise_for_status()
    return response.json()


def fresh_key():
    return post("auth/api-keys", {"name": "Fixture", "expiresInDays": 1}, auth).json()["id"]
sample = {"repository": scan["repository"], "sourceId": str(uuid.uuid4()), "boundary":"App",
          "measuredAt":datetime.now(timezone.utc).isoformat(), "intensitySource":"Meter",
          "energyKwh":2, "gridGPerKwh":120, "embodiedG":10, "requests":2000}
bodies = {
    "submitJob": {**scan, "gitBranch":"develop", "scanId":str(uuid.uuid4())},
    "reviewFinding": {"revision":finding["revision"], "comment":"Investigated"},
    "recordMeasurement":sample, "estimateCarbon":sample,
    "compareCarbon":{"baseline":sample,"candidate":{**sample,"energyKwh":1}},
    "savePolicy":{"minScore":80,"maxSci":1.5,"maxEdr":5},
    "saveTarget":{"annualKg":1000,"annualKwh":2500},
    "saveRules":{"version":"v1","ruleIds":["GREEN1"]},
    "manageAccount": account("role"), "recoverPassword": recovery(),
    "login": LOGIN,
    "logout": {},
    "refreshSession": {},
    "register": {**user, "organization": os.environ.get("ECOSCAN_ORG") or "acme",
                 "email": "reader-" + LOGIN["email"]},
    "createTeam": {**team, "name": "New Team"},
    "updateTeam": {**team, "lead": "New Lead"},
    "createApiKey": {"name": "Review", "expiresInDays": 1},
    "ingestScan": scan,
    "ingestScanBatch": {"scans": [scan]},
    "receiveGcpPubSubPush": {
        "message": {"messageId": RUN, "data": base64.b64encode(json.dumps(scan).encode()).decode()},
        "subscription": "projects/test/subscriptions/contract",
    },
}
control_ids = set()
paths = {
    "jobStatus":{"jobId":job_id},
    "revokeKey":{"keyId":fresh_key()}, "rotateKey":{"keyId":fresh_key()},
    **{name: {"findingId":str(finding["id"])} for name in ("findingDetail","reviewFinding","findingHistory")},
    **{name: {"scanUuid":scan_uuid} for name in ("scanFindings","scanComparison","scanSci")},
    "getTeamDetail": {"teamId": str(team_id)},
    "updateTeam": {"teamId": str(team_id)},
    "getScanByUuid": {"scanUuid": scan_uuid},
    "revokeSession": {"sessionId": session},
}


@schemathesis.hook
def before_add_examples(ctx, examples):
    """Add a valid control without replacing any generated or documented cases."""
    op = ctx.operation
    name = op.definition.raw["operationId"]
    params = {}
    if name in paths:
        params["path_parameters"] = paths[name]
    if name in {"getRepositoryDetail","repositoryBranches"}:
        params["query"] = {"repo": scan["repository"]}
    if name in bodies:
        params.update(body=bodies[name], media_type="application/json")
    control = op.Case(**params)
    control_ids.add(control.id)
    examples.append(control)


@schemathesis.hook
def after_call(ctx, case, response):
    if os.getenv("TRACE_CONTRACT") and case.meta:
        print(ctx.operation.label, case.meta.generation.mode.value, response.status_code, flush=True)
    if case.id in control_ids and not 200 <= response.status_code < 300:
        raise AssertionError(f"{ctx.operation.label} control returned {response.status_code}")


@schemathesis.hook
def before_call(ctx, case, kwargs):
    name = ctx.operation.definition.raw["operationId"]
    if name=="recoverPassword" and case.id in control_ids:
        case.body.update(recovery())
    if name in {"login","recoverPassword","register","refreshSession","logout"}:
        time.sleep(0.06)
    # Model cross-field dependencies that OpenAPI cannot express. Leave all
    # negative cases untouched, including malformed credentials and envelopes.
    if case.id not in control_ids and case.meta and case.meta.generation.mode.value == "positive":
        bind_dependencies(name, case)
    if name == "reviewFinding" and (case.id in control_ids or (case.meta and case.meta.generation.mode.value == "positive")):
        case.path_parameters.update(paths[name])
        current = review_state()
        # Generated scan examples can reuse a repository seen in a response.
        # Restore an open finding before exercising a valid review transition.
        if current["status"] == "resolved":
            post("scans", {**scan, "repository": review_repo}, auth)
            current = review_state()
        case.body.update(revision=current["revision"])
        if case.id not in control_ids:
            for field in ("comment", "assignee"):
                value = case.body.get(field)
                if value and any(ord(c) < 32 or 127 <= ord(c) < 160 for c in value):
                    case.body[field] = "Review"
            if not (case.body.get("comment") or "").strip():
                case.body["comment"] = "Review"
            if case.body.get("status") in ("accepted","false_positive"):
                case.body["expiresAt"] = (datetime.now(timezone.utc) + timedelta(days=7)).isoformat()
                case.body["comment"] = "Exception under review"
            else:
                case.body.pop("expiresAt", None)
    if name not in PUBLIC:
        case.headers.update(auth)
    if name in {"logout", "refreshSession"}:
        # Both operations consume a session. Keep the suite owner independent.
        isolated = post("auth/login", LOGIN)
        case.cookies.update(isolated.cookies.get_dict())


def bind_scan(item):
    for key in ("scanScope","rulePackVersion","ruleIds"):
        item.pop(key,None)
    for field in ("defaultBranch","rulesetVersion","cloudProvider","intensitySource","boundary"):
        if item.get(field) is not None:
            item[field] = "main" if field=="defaultBranch" else "fixture"
    if item.get("observedAt") is not None:
        item["observedAt"] = datetime.now(timezone.utc).isoformat()
    item["organization"] = TENANT
    if model := item.get("carbonModel"):
        item["methodologyVersion"] = "ecoscan-1"
        energy = min(model["energyKwh"], 1000000)
        model.update(energyKwh=energy, operationalKwh=energy,
                     avoidableKwh=min(model["avoidableKwh"], energy),
                     operationalKg=energy * model["gridGPerKwh"] / 1000,
                     embodiedKg=min(model["embodiedKg"], 1000000))


def bind_dependencies(name, case):
    if name == "login":
        case.body.update(LOGIN)
    elif name == "manageAccount":
        case.body=account("role")
    elif name=="recoverPassword":
        case.body=recovery()
    elif name=="saveRules":
        case.body["enforce"]=False
    elif name == "register":
        case.body.pop("invitationCode", None)
        case.body.update(organization=bodies[name]["organization"],
                         email=secrets.token_hex(12) + "@example.org")
    elif name in ("createTeam", "updateTeam"):
        if name=="updateTeam":
            case.path_parameters.update(paths[name])
        seen = set()
        for member in case.body.get("members", []):
            if member["id"].strip() in seen:
                member["id"] = str(uuid.uuid4())
            seen.add(member["id"].strip())
    elif name in {"getRepositoryDetail","repositoryBranches"}:
        case.query.update(repo=scan["repository"], org=TENANT)
    elif name in ("revokeKey","rotateKey"):
        case.path_parameters.update(keyId=fresh_key())
    elif name in ("estimateCarbon","recordMeasurement","compareCarbon"):
        for item in ([case.body] if name!="compareCarbon" else [case.body["baseline"],case.body["candidate"]]):
            for key in ("windowStart","energyErrorKwh","energySource"):
                item.pop(key,None)
            item.update(repository=sample["repository"],sourceId=str(uuid.uuid4()),boundary="App",intensitySource="Test",measuredAt=sample["measuredAt"])
    elif name in paths and name != "revokeSession":
        if str(case.meta.phase.name).lower().endswith("stateful"):
            return
        case.path_parameters.update(paths[name])
        if "org" in case.query:
            case.query["org"] = TENANT
    elif name in {"ingestScan","submitJob"}:
        bind_scan(case.body)
    elif name == "ingestScanBatch":
        for item in case.body["scans"]:
            bind_scan(item)
    elif name == "receiveGcpPubSubPush":
        case.body["message"]["data"] = bodies[name]["message"]["data"]
