"""Generate the dashboard catalog from the sibling CLI rulebook."""
from pathlib import Path
import json
import re

root = Path(__file__).resolve().parents[1]
cli = root.parent / 'ecoscan-cli'
version = re.search(r'^version = "([^"]+)"', (cli/'Cargo.toml').read_text(), re.M)[1]
native = (cli/'rules/native.inc').read_text()
examples = {}
sources = {}
# Native examples use either quoted strings or Rust raw strings for markup.
literal = r'("(?:\\.|[^"\\])*"|r#".*?"#)'
pair_pattern = re.compile(r'^\s*' + literal + r',\s*' + literal + r'\s*(?:\)|,\s*source:)', re.M)
for chunk in native.split('check!("')[1:]:
    rid = chunk.split('"')[0]
    pair = pair_pattern.search(chunk)
    if not pair:
        raise ValueError(f'Missing native examples for {rid}')
    examples[rid] = [item[3:-2] if item.startswith('r#"') else json.loads(item) for item in pair.groups()]
    source = re.search(r'source: "(https://[^"]+)"', chunk)
    if source:
        sources[rid] = source[1]
entries = []
family = ''
for line in (cli/'RULEBOOK.md').read_text().splitlines():
    if line.startswith('## '):
        family = re.sub(r' \(\d+ rules\)$','',line[3:])
    if not line.startswith('| ') or family.startswith('Rule Count'):
        continue
    fields = [re.sub('<[^>]*>', '', s).strip().strip('`') for s in re.split(r'(?<!\\)\|',line)[1:-1]]
    rid = fields[0]
    if rid in ('Rule ID','ID') or not rid:
        continue
    if len(fields) >= 8:
        _,_,stage,severity,_,lang,title,fix = fields[:8]
    elif len(fields)==5:
        _,lang,stage,title,fix=fields
        severity='minor'
    elif len(fields)==3 and family == 'Original allocation checks':
        _,title,fix=fields
        lang='rust' if rid.startswith('ES-RS') else 'python'
        severity,stage='minor','review'
        examples[rid]=[title,fix]
    else:
        continue
    entries.append(dict(id=rid,family=family,language=lang,stage=stage,severity=severity,title=title,fix=fix,examples=examples.get(rid)))
    if rid in sources:
        entries[-1]['source'] = sources[rid]
metadata = dict(version=version, entries=len(entries), ids=len({r['id'] for r in entries}))
(root/'src/data/ruleMetadata.json').write_text(json.dumps(metadata, indent=2)+'\n')
(root/'src/data/catalog.json').write_text(json.dumps(entries, indent=2, ensure_ascii=False)+'\n')
