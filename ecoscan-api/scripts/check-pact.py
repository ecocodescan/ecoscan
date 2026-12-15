"""Verify consumer interactions against the exported provider schema in both directions."""
import json
import re
from urllib.parse import unquote
from pathlib import Path
import yaml
from jsonschema import Draft202012Validator

spec = yaml.safe_load(Path("openapi.yaml").read_text())
pact = json.loads(Path("pact.json").read_text())


def check(value, schema):
    # Component references in exported OAS 3.1 schemas are document-relative.
    Draft202012Validator({"components": spec["components"], "allOf": [schema]}).validate(value)


def operation(request):
    for path, ops in spec["paths"].items():
        template = re.sub(r"\{([^}]+)\}", r"(?P<\1>[^/]+)", path)
        match = re.fullmatch(template, request["path"])
        if match:
            op = ops[request["method"].lower()]
            validate_parameters(request, op, match.groupdict())
            return op
    raise ValueError(request["path"])


def validate_parameters(request, op, path):
    query = request.get("query", {})
    headers = {k.lower(): v for k, v in request.get("headers", {}).items()}
    if any("BearerAuth" in option for option in op.get("security", [])):
        assert re.fullmatch(r"Bearer \S+", headers.get("authorization", "")), op["operationId"]
    declared = set()
    for param in op.get("parameters", []):
        name = param["name"]
        if param["in"] == "query":
            declared.add(name)
            values = query.get(name, [])
        elif param["in"] == "path":
            values = [unquote(path[name])]
        else:
            continue
        if param.get("required"):
            assert values, f"Missing {name} on {op['operationId']}"
        schema = param["schema"]
        for value in values:
            check(int(value) if schema.get("type") == "integer" else value, schema)
    assert not query.keys() - declared, f"Undeclared query parameters on {op['operationId']}"


assert pact["interactions"]
for interaction in pact["interactions"]:
    req, res = interaction["request"], interaction["response"]
    op = operation(req)
    if "requestBody" in op:
        check(req.get("body"), op["requestBody"]["content"]["application/json"]["schema"])
    response = op["responses"][str(res["status"])]
    check(res["body"], response["content"]["application/json"]["schema"])
    print("PASS", req["method"], req["path"])
