# Ecoscan Sustainability Rule Book (ecoCode Engine v0.0.1)

Complete reference catalog covering **334 catalog entries (307 distinct IDs)** across **23 languages & ecosystems** and **7 frameworks**.

![The CLI selects rule candidates during analysis, then evaluates policy and produces a preview.](../docs/images/scanner.svg)

## How to investigate a rule

Use `ecoscan rules ranges RULE_ID` for proposed inputs. The [benchmark guide](benchmarks/README.md) includes measured CPU ranges, limitations and the paired energy input format.

Start with the rule ID in the report or the dashboard. Search this page for the exact ID and check the target language. A single ID may have more than one entry. Confidence describes the detector's review hint. Severity affects prioritization. Neither is a measured amount of electricity.

From `ecoscan-cli/` after a [source build](README.md#first-scan-from-source), run the following commands.

```sh
target/release/ecoscan rules explain ES-PY-21
target/release/ecoscan scan tests/fixtures --rule ES-PY-21,ES-PY-22 --metadata-preview
target/release/ecoscan rules verify
```

### Worked review of two Django checks

[The fixture](tests/fixtures/analytics.py) counts paid orders and checks for any unpaid orders. The first operation needs a number. The second only needs a yes or no. The two detectors flag different expressions, even though both may materialize an entire result. The CLI labels a minor finding `MINOR` when explaining a rule and sends `MEDIUM` in the API envelope. The [upload mapping](src/api_client.rs) also maps info to low and major to high. Critical keeps the same name.

```python
# Original operations in the fixture
paid = len(Order.objects.filter(paid=True))
if Order.objects.filter(paid=False):
    df.to_parquet(path, compression=None)
```

```python
# Candidate when the caller never consumes the matching rows
paid = Order.objects.filter(paid=True).count()
if Order.objects.filter(paid=False).exists():
    df.to_parquet(path, compression=None)
```

Check empty results, one matching row and a realistic large result. Verify the count and whether the export runs. Compare query counts and rows transferred under the same workload. If later code already needs the fetched objects, an extra query can make the change counterproductive. The Parquet compression decision belongs to `ES-PY-23` and is deliberately unchanged.

### Maintain the catalog

The [dashboard generator](../dashboard/scripts/catalog.py) reads these tables and the [native example pairs](rules/native.inc). Preserve table headings, column order and ID anchors. After editing a detector, check a positive case and a counterexample, run `rules verify` from a fresh build, then run `npm run generate:catalog` from `dashboard/`. Review metadata counts and the individual examples together.

## Rule Count Summary by Framework

| Framework | Source Reference | Rules |
|---|---|---:|
| Creedengo / ecoCode Rules Specifications (`rules`, `flutter-mobile`, `rust`) | https://github.com/green-code-initiative/creedengo-rules-specifications | 179 |
| CAST Highlight Green Impact Patterns | https://doc.casthighlight.com/greenpatterns/ | 24 |
| Green Software Foundation (GSF) Green Patterns & Green AI | https://patterns.greensoftware.foundation | 18 |
| RGESN 2024 — General Framework for Ecodesign of Digital Services | https://ecoresponsable.numerique.gouv.fr/publications/referentiel-general-ecoconception/ | 7 |
| Green Web Foundation, W3C Web Sustainability Guidelines (WSG) & INR GR491 / CNUMR | https://www.w3.org/TR/web-sustainability-guidelines/ | 9 |
| Green Metrics Tool (Green Coding Solutions) | https://github.com/green-coding-solutions/green-metrics-tool | 5 |
| AWS Well-Architected Sustainability Pillar & Checkov IaC | https://docs.aws.amazon.com/wellarchitected/latest/sustainability-pillar/sustainability-pillar.html | 4 |
| Ecoscan original Python heuristics | [Python ranges](https://docs.python.org/3/library/stdtypes.html#ranges) | 7 |
| Ecoscan original Rust heuristics | [Slice copies](https://doc.rust-lang.org/std/primitive.slice.html#method.to_vec) | 3 |
| Ecoscan native checks with paired examples | [Executable rule definitions](rules/native.inc) | 78 |
| **Total catalog entries** | | **334** |

---

## Native rule examples

Run `ecoscan rules verify` for registry checks and paired examples. Use `ecoscan rules explain ES-VUE-04` to inspect an example and a counterexample. The 78 entries below have in-progress status, minor severity and manual remediation. A high confidence label describes the code pattern. Environmental benefit requires workload measurement. Advisory checks depend on the application context. The ten-minute effort value is a planning default.

The catalog includes multiple language and maturity variants for some IDs. `GCI519`, `GCI520` and `GCI602` are reference entries without automatic detectors. `ecoscan rules coverage` reports IDs outside the paired suite. Other detectors also have unit and integration coverage.

| Rule ID | Target | Confidence | Finding | Review action |
|---|---|---|---|---|
| <a id="ES-RS-04"></a>`ES-RS-04` | rust | high | Compiling a literal regex on every iteration repeats compilation | Construct the regex once outside the loop. |
| <a id="ES-RS-05"></a>`ES-RS-05` | rust | high | Rebuilding HTTP clients discards connection pools | Reuse a reqwest client across iterations where settings match. |
| <a id="ES-RS-06"></a>`ES-RS-06` | rust | advisory | Continuous nonblocking receives can spin on an empty channel | Await recv or introduce bounded backoff on empty polls. |
| <a id="ES-RS-07"></a>`ES-RS-07` | rust | advisory | Collecting a range into a vector just to iterate allocates memory | Iterate the range directly if owned storage is unnecessary. |
| <a id="ES-RS-08"></a>`ES-RS-08` | rust | high | Cloning a collection before borrowing its iterator can copy every element | Borrow the original collection when no snapshot is needed. |
| <a id="ES-RS-09"></a>`ES-RS-09` | rust | advisory | Repeated serialization of the same literal adds CPU work | Serialize the constant once before iteration. |
| <a id="ES-RS-10"></a>`ES-RS-10` | rust | advisory | Reading an entire file to count lines increases peak memory | Use a buffered reader and preserve read error handling. |
| <a id="ES-RS-11"></a>`ES-RS-11` | rust | advisory | Spawning a task per item can exceed available concurrency | Review fan-out and use bounded concurrency for unbounded inputs. |
| <a id="ES-RS-12"></a>`ES-RS-12` | rust | advisory | Allocating a fixed large scratch buffer per iteration increases churn | Reuse a buffer when ownership and clearing requirements permit. |
| <a id="ES-VUE-01"></a>`ES-VUE-01` | vue | advisory | Filtering or mapping a list in v-for repeats work on render | Move the derived list to a computed property. |
| <a id="ES-VUE-02"></a>`ES-VUE-02` | vue | high | Sorting or reversing the source in v-for mutates render state | Derive a sorted copy with a computed property. |
| <a id="ES-VUE-03"></a>`ES-VUE-03` | vue | advisory | Deep watchers can traverse large object graphs on every change | Watch narrow projections or bound traversal depth. |
| <a id="ES-VUE-04"></a>`ES-VUE-04` | vue | advisory | A mounted interval can outlive its component | Store the timer handle and clear it during unmount. |
| <a id="ES-VUE-05"></a>`ES-VUE-05` | vue | advisory | Global event subscriptions can survive unmount | Remove the handler on unmount or pass a lifecycle-bound abort signal. |
| <a id="ES-VUE-06"></a>`ES-VUE-06` | vue | advisory | JSON serialization inside a bound attribute repeats on render | Cache serialization until the data changes. |
| <a id="ES-VUE-07"></a>`ES-VUE-07` | vue | advisory | Rendering thousands of literal list items creates a large DOM | Paginate or virtualize large lists after measuring render cost. |
| <a id="ES-VUE-10"></a>`ES-VUE-10` | vue | advisory | Chart instances may retain buffers after a component unmounts | Dispose the chart or destroy the instance on unmount. |
| <a id="ES-SQL-01"></a>`ES-SQL-01` | sql | advisory | Deep OFFSET pagination can scan many discarded rows | Consider keyset pagination with stable ordering and a unique tie breaker. |
| <a id="ES-SQL-02"></a>`ES-SQL-02` | sql | advisory | Random ordering for a small sample can sort the entire dataset | Consider sampling when approximate results and the distribution are acceptable. |
| <a id="ES-SQL-04"></a>`ES-SQL-04` | sql | high | Duplicate elimination on the same grouped key can repeat work | Review DISTINCT when the same key is already grouped. |
| <a id="ES-SQL-07"></a>`ES-SQL-07` | sql | advisory | Ordering by a constant creates unnecessary sorting intent | Use a deterministic key for ordering or remove the clause. |
| <a id="ES-CTR-01"></a>`ES-CTR-01` | dockerfile | advisory | Copying all sources before dependency install invalidates the install layer | Copy manifests and locks first when install scripts permit. |
| <a id="ES-CTR-03"></a>`ES-CTR-03` | dockerfile | advisory | Including development packages in the Node runtime increases image size | Use npm ci --omit=dev for production-only installs. |
| <a id="ES-CTR-04"></a>`ES-CTR-04` | dockerfile | advisory | Compilers installed in the final image increase transfer costs | Build artifacts in a separate stage if compilation is only needed during build. |
| <a id="ES-CTR-06"></a>`ES-CTR-06` | dockerfile | advisory | Explicitly installing recommended packages can pull unnecessary dependencies | Review whether --no-install-recommends is sufficient. |
| <a id="ES-PY-08"></a>`ES-PY-08` | python | advisory | Concatenating frames inside a loop repeatedly copies growing data | Collect frames and concatenate once if intermediate results are unused. |
| <a id="ES-PY-09"></a>`ES-PY-09` | python | high | Materializing all lines before iteration increases peak memory | Iterate the text stream directly unless a snapshot is necessary. |
| <a id="ES-PY-10"></a>`ES-PY-10` | python | advisory | Loading a CSV just to inspect its head reads unnecessary rows | Pass nrows for a bounded preview after considering dtype inference. |
| <a id="ES-PY-11"></a>`ES-PY-11` | python | advisory | Appending to a NumPy array per iteration reallocates storage | Accumulate a list or preallocate the final array. |
| <a id="ES-PY-12"></a>`ES-PY-12` | python | advisory | Creating a Series for every row incurs iteration overhead | Prefer a vectorized operation or itertuples if semantics permit. |
| <a id="ES-PY-13"></a>`ES-PY-13` | python | advisory | Converting an array to a list to count rows allocates Python objects | For a non-scalar array use len directly. |
| <a id="ES-PY-14"></a>`ES-PY-14` | python | advisory | Compiling a literal pattern in a loop repeats regex lookups | Reuse a compiled pattern outside the loop. |
| <a id="ES-PY-15"></a>`ES-PY-15` | python | high | Building a list before any prevents short circuiting | Use a generator if evaluating the remaining expressions has no side effects. |
| <a id="ES-PY-16"></a>`ES-PY-16` | python | high | Building a list before all evaluates every item | Pass a generator when remaining evaluations have no required side effects. |
| <a id="ES-PY-17"></a>`ES-PY-17` | python | advisory | Fetching an entire result for iteration can exhaust memory | Use a streaming cursor or bounded fetchmany batches. |
| <a id="ES-PY-18"></a>`ES-PY-18` | python | advisory | Opening HTTP sessions per iteration prevents connection reuse | Move the session outside the loop if authentication state can be shared. |
| <a id="ES-PY-19"></a>`ES-PY-19` | python | advisory | Serializing a complete JSON string before a file write adds a buffer | Use json.dump for streaming when partial writes are safe. |
| <a id="ES-PY-20"></a>`ES-PY-20` | python | advisory | Reading a complete file before hashing increases peak memory | Use hashlib.file_digest or incremental updates. |
| <a id="ES-AI-01"></a>`ES-AI-01` | python | high | Loading a fixed model for every iteration repeats initialization | Load once when model state may be reused. |
| <a id="ES-AI-02"></a>`ES-AI-02` | python | advisory | Reloading a fixed tokenizer adds repeated setup cost | Reuse the tokenizer where configuration is unchanged. |
| <a id="ES-AI-03"></a>`ES-AI-03` | python | advisory | Tokenizing identical literal text per iteration repeats work | Cache the encoded constant for deterministic tokenizers. |
| <a id="ES-AI-04"></a>`ES-AI-04` | python | advisory | A CPU round trip immediately before CUDA increases transfer traffic | Keep data on its target device when device identity permits. |
| <a id="ES-AI-05"></a>`ES-AI-05` | python | advisory | Moving to CUDA then immediately to CPU adds a redundant transfer | Choose the destination once before transfer. |
| <a id="ES-AI-06"></a>`ES-AI-06` | python | advisory | Generating embeddings for a fixed string inside a loop repeats inference | Cache deterministic embeddings keyed by model and input. |
| <a id="ES-AI-07"></a>`ES-AI-07` | python | advisory | Single-item prediction calls can underutilize vector hardware | Use bounded batches when latency and memory budgets permit. |
| <a id="ES-AI-08"></a>`ES-AI-08` | python | advisory | Clearing the CUDA allocation cache per iteration defeats reuse | Profile peak memory before forcing allocator cleanup. |
| <a id="ES-AI-09"></a>`ES-AI-09` | python | advisory | Synchronizing CUDA after each item can serialize execution | Synchronize at batch boundaries if correctness and timing allow. |
| <a id="ES-AI-10"></a>`ES-AI-10` | python | advisory | Converting a tensor to a list before rebuilding it copies values | Use clone or detach with the intended dtype and device. |
| <a id="ES-AI-11"></a>`ES-AI-11` | python | advisory | Repeatedly loading one checkpoint performs disk and allocation work | Load immutable checkpoint data before processing the batch. |
| <a id="ES-AI-12"></a>`ES-AI-12` | python | advisory | Converting a tensor to NumPy and directly back adds wrapper overhead | Keep the original tensor if sharing and gradient semantics allow. |
| <a id="ES-SH-01"></a>`ES-SH-01` | shell | high | An unconditional empty shell loop spins continuously | Block on an event or use bounded polling. |
| <a id="ES-SH-02"></a>`ES-SH-02` | shell | advisory | A tight HTTP polling loop can saturate services | Use bounded retries with increasing delays. |
| <a id="ES-SH-03"></a>`ES-SH-03` | shell | advisory | Spawning basename for each file adds process overhead | Consider shell parameter expansion if path semantics match. |
| <a id="ES-SH-04"></a>`ES-SH-04` | shell | advisory | Repeated expr arithmetic launches external processes | Use shell arithmetic for validated integers. |
| <a id="ES-SH-05"></a>`ES-SH-05` | shell | advisory | Cloning a fixed repository in a loop repeats network transfers | Reuse a checkout when isolation permits. |
| <a id="ES-SH-06"></a>`ES-SH-06` | shell | advisory | Piping cat into grep creates an extra process | Pass the input file directly if grep options preserve output semantics. |
| <a id="ES-SH-07"></a>`ES-SH-07` | shell | advisory | Sorting twice for uniqueness can add a process | Consider sort -u when collation and equivalence match. |
| <a id="ES-CI-04"></a>`ES-CI-04` | kubernetes | advisory | Fetching the complete Git history increases checkout transfer | Keep shallow checkout unless tags or historical analysis are required. |
| <a id="ES-CI-05"></a>`ES-CI-05` | kubernetes | advisory | Long artifact retention increases CI storage | Align artifact TTL with actual audit and debugging needs. |
| <a id="ES-CI-06"></a>`ES-CI-06` | kubernetes | advisory | Maximum artifact compression can waste CPU on compressed output | Measure upload time and compression ratio for archives. |
| <a id="ES-CI-07"></a>`ES-CI-07` | kubernetes | advisory | Disabling matrix fail-fast can keep expensive failed builds running | Use fail-fast unless all matrix results are needed. |
| <a id="ES-K8S-01"></a>`ES-K8S-01` | kubernetes | advisory | Every-minute CronJobs may create excessive pods | Review the required schedule and batch work where possible. |
| <a id="ES-K8S-03"></a>`ES-K8S-03` | kubernetes | advisory | Concurrent CronJobs can overlap and duplicate work | Consider Forbid for non-overlapping jobs if skipped runs are acceptable. |
| <a id="ES-K8S-05"></a>`ES-K8S-05` | kubernetes | advisory | Always pulling a digest-pinned image adds registry checks | Review IfNotPresent where admission and freshness policies permit. |
| <a id="ES-K8S-06"></a>`ES-K8S-06` | kubernetes | advisory | Large successful job history retains Kubernetes objects | Limit successful job retention when logs are stored elsewhere. |
| <a id="ES-TF-01"></a>`ES-TF-01` | terraform | advisory | Detailed instance monitoring increases telemetry volume | Select detailed metrics only for workloads requiring that resolution. |
| <a id="ES-TF-02"></a>`ES-TF-02` | terraform | advisory | Long database snapshot retention increases storage | Review backup retention against recovery and compliance objectives. |
| <a id="ES-TF-03"></a>`ES-TF-03` | terraform | advisory | A fixed capacity mode can prevent idle capacity reduction | Consider demand-based scaling after reviewing traffic and latency constraints. |
| <a id="ES-JS-01"></a>`ES-JS-01` | typescript, javascript | advisory | Mapping before some constructs an intermediate array | Fuse pure mapping into the predicate to allow short circuiting. |
| <a id="ES-JS-02"></a>`ES-JS-02` | typescript, javascript | advisory | Filtering a complete array for the first match retains unnecessary elements | Use find for pure predicates where only the first result is needed. |
| <a id="ES-JS-03"></a>`ES-JS-03` | typescript, javascript | advisory | Sorting all numbers to find the minimum adds unnecessary comparisons | Use a single pass with the appropriate empty-input behavior. |
| <a id="ES-JS-04"></a>`ES-JS-04` | typescript, javascript | advisory | Constructing a formatter inside a loop repeats locale setup | Reuse Intl formatters with the same locale and options. |
| <a id="ES-JS-05"></a>`ES-JS-05` | typescript, javascript | advisory | Materializing a set to count its entries allocates an array | Use the set size property directly. |
| <a id="ES-HTML-01"></a>`ES-HTML-01` | html | advisory | A font preload without `crossorigin` can cause a second download | Match the font request’s CORS mode and verify reuse. |
| <a id="ES-JS-06"></a>`ES-JS-06` | typescript, javascript | advisory | Synchronous XMLHttpRequest can block the browser main thread | Use asynchronous XHR or fetch and update completion and error handling. |
| <a id="ES-PY-21"></a>`ES-PY-21` | python | advisory | Taking the length of a fresh Django QuerySet can fetch all matching rows | Use `count()` for totals and `exists()` for presence. |
| <a id="ES-PY-22"></a>`ES-PY-22` | python | advisory | Testing a fresh Django QuerySet for truth can fetch all matching rows | Use `exists()` when the rows themselves are unnecessary. |
| <a id="ES-PY-23"></a>`ES-PY-23` | python | advisory | Disabling Parquet compression can increase storage and transfer volume | Compare compressed bytes and read/write CPU cost on representative data. |

### Public guidance and detector limits

The [Green Software Foundation describes how contributors reviewed its patterns](https://greensoftware.foundation/stories/green-software-patterns/). The five checks below are Ecoscan interpretations. Their authorship and review status are separate from those of the public guidance. They use the `custom` source and `in-progress` status. Default scans include them. Approved-only scans exclude them. Each finding links to a primary reference. No energy savings have been measured for these detectors.

| Check | Evidence | Scope and verification |
|---|---|---|
| `ES-HTML-01` | [Houssein Djirdeh, Jeremy Wagner and Milica Mihajlija on font preloads](https://web.dev/articles/preload-critical-assets) and [GSF on request counts](https://patterns.greensoftware.foundation/development/web-performance/keep-request-counts-low/) | Looks for a static font preload with an external or relative URL and no `crossorigin` attribute. Check for duplicate transfers in a cold browser load. |
| `ES-JS-06` | [Anne van Kesteren’s WHATWG XHR standard](https://xhr.spec.whatwg.org/#the-open()-method) and [GSF on asynchronous calls](https://patterns.greensoftware.foundation/development/use-async-instead-of-sync/) | Requires a single `new window.XMLHttpRequest()` declaration followed immediately by a matching `.open(..., ..., false)` statement. Bare constructors could run in workers. Compare main-thread blocking time. Faster rendering alone does not establish an energy reduction. |
| `ES-PY-21` | [Django on count](https://docs.djangoproject.com/en/5.2/topics/db/optimization/#use-queryset-count) and [Malcolm Tredinnick on result reuse](https://code.djangoproject.com/ticket/4739#comment:2) | Matches `len()` directly around `Model.objects.all()`, `filter()` or `exclude()`. Compare returned rows and total SQL queries. |
| `ES-PY-22` | [Django on existence tests](https://docs.djangoproject.com/en/5.2/topics/db/optimization/#use-queryset-exists), [Luke Plant on caching](https://code.djangoproject.com/ticket/17311#comment:1) and [GSF on reducing data transfer](https://patterns.greensoftware.foundation/development/data-handling/reduce-transmitted-data/) | Checks the same direct queries in conditions, `not` and `bool()`. Both Django rules skip stored query variables because reusing a populated cache may avoid another query. Verify the ORM and query plan. |
| `ES-PY-23` | [pandas Parquet options](https://pandas.pydata.org/docs/reference/api/pandas.DataFrame.to_parquet.html) and [GSF on storage compression](https://patterns.greensoftware.foundation/development/data-handling/compress-stored-data/) | Looks for an explicit `compression=None` keyword on `df.to_parquet()`. Confirm pandas semantics. Keep compression off if CPU overhead outweighs the storage and transfer benefit. |

Run just these checks from the CLI source directory with a local build.

```sh
cargo run --locked -- scan --no-history --rule ES-HTML-01,ES-JS-06,ES-PY-21,ES-PY-22,ES-PY-23 ./tests/fixtures
```

## Original allocation checks

These review hints are in progress. They assume unshadowed Python built-ins and standard Rust slices with side-effect-free Clone implementations. Review ownership and lifetimes before changing Rust borrows. The scanner excludes comments and strings. Measure the actual workload before claiming savings.

| ID | Pattern | Suggested code |
|---|---|---|
| ES-PY-01 | `len(list(range(n)))` | `len(range(n))` |
| ES-PY-02 | `sum(list(range(n)))` | `sum(range(n))` |
| ES-PY-03 | `for i in list(range(n)):` | `for i in range(n):` |
| ES-PY-04 | `tuple(list(range(n)))` | `tuple(range(n))` |
| ES-PY-05 | `min(list(range(n)))` | `min(range(n))` |
| ES-PY-06 | `max(list(range(n)))` | `max(range(n))` |
| ES-PY-07 | `set(list(range(n)))` | `set(range(n))` |
| ES-RS-01 | `slice.to_vec().len()` | `slice.len()` |
| ES-RS-02 | `slice.to_vec().is_empty()` | `slice.is_empty()` |
| ES-RS-03 | `slice.to_vec().as_slice()` | `slice` |

## Custom Rules & Inline Suppression

### Defining Custom Rules (`-r` / `--rule` or `.ecoscan.toml`)

1. **TOML/JSON Rule File**: Pass `-r rules/custom-rules.example.toml` or declare `[[custom_rules]]` inside `.ecoscan.toml`.
2. **Inline CLI Custom Rule**: Pass `-r "ID|Title|Langs|Severity|Regex|Fix"`, e.g.:
   ```bash
   ecoscan scan . -r "NO-POLL|Avoid tight sleep loops|python,js|major|sleep\(0\.|Use async timers"
   ```

### Inline Suppression

Add `ecoscan-ignore` on the same line or directly preceding line:
```python
# ecoscan-ignore CAST-06
cursor.execute("SELECT id FROM lookup_cache")
```

---

## Creedengo / ecoCode Rules Specifications (179 rules)

Official Reference: https://github.com/green-code-initiative/creedengo-rules-specifications

| Rule ID | Ref / PR | Maturity | Severity | Issue Type | Languages | Rule Name | Suggested Fix |
|---|---|---|---|---|---|---|---|
| `GCI1` | GCI1 | approved | `minor` | database-sql | java, kotlin | Avoid Spring repository call in loop or stream operations | Batch lookups outside the loop using findAllById(ids), IN queries, or a single aggregated repository query. |
| `GCI2` | GCI2 | approved | `minor` | algorithm-cpu | java, php | Avoid multiple if-else statements on the same variable | Use a switch/match statement or lookup table instead of 3+ conditional branches on the same variable. |
| `GCI2` | GCI2 | in-progress | `minor` | algorithm-cpu | javascript, typescript, csharp, rust, kotlin | Avoid multiple if-else statements on the same variable | Replace repeated branches on the same variable with switch/match or a static map lookup. |
| `GCI2` | GCI2 (deprecated in Python) (PR #427) | deprecated | `minor` | algorithm-cpu | python | Avoid multiple if-else statements on the same variable | Prefer match-case or dictionary dispatch where clearer. |
| `GCI3` | GCI3 | approved | `minor` | algorithm-cpu | java, php | Avoid getting the size of the collection in the loop condition | Store the collection size in a local variable before the loop or use an enhanced for/foreach iterator. |
| `GCI3` | GCI3 | in-progress | `minor` | algorithm-cpu | javascript, typescript, rust, dart | Avoid getting the size of the collection in the loop condition | Cache length before the loop or iterate directly using for..of / Rust iterators. |
| `GCI4` | GCI4 | approved | `minor` | algorithm-cpu | php, python | Avoid using global variables inside functions | Pass required state explicitly as function parameters so variables reside in fast local scope. |
| `GCI4` | GCI4 | in-progress | `minor` | algorithm-cpu | javascript, typescript, rust | Avoid using mutable global variables inside functions | Pass values as function parameters or scoped references instead of reading/mutating globals. |
| `GCI5` | GCI5 | approved | `minor` | database-sql | java | Use PreparedStatement instead of Statement | Replace connection.createStatement() with connection.prepareStatement(...) and bind parameters. |
| `GCI7` | GCI7 | approved | `minor` | algorithm-cpu | python | Avoid creating trivial getter and setter methods in classes | Access public attributes directly or use @property only when computed validation is genuinely required. |
| `GCI7` | GCI7 | in-progress | `minor` | algorithm-cpu | javascript, typescript, rust | Avoid trivial getter/setter wrappers adding call overhead | Expose direct fields or borrowed references (&T) when no invariant enforcement is needed. |
| `GCI9` | GCI9 | approved | `major` | network-payload | javascript, typescript | Importing everything from a library should be avoided | Use tree-shakeable subpath imports (e.g., import isEmpty from 'lodash/isEmpty') or native JS built-ins. |
| `GCI10` | GCI10 | approved | `minor` | network-payload | python, xml | Avoid using unoptimized vector images (SVG) | Optimize SVG assets with SVGO or SVG Cleaner to strip metadata/namespaces/comments and round path coordinates. |
| `GCI10-JAVA` | GCI10 (PR #154) (PR #154) | open-pr | `minor` | network-payload | java | Optimize inline SVG strings in Java | Minify inline SVGs using SVGO/SVG Cleaner: shorten IDs, approximate coordinates to <=3 decimals, remove editor metadata. |
| `GCI10` | GCI10 | in-progress | `minor` | network-payload | javascript, typescript, php, html, rust | Avoid using unoptimized vector images (SVG) | Run inline SVG templates through SVGO before embedding in code. |
| `GCI11` | GCI11 | approved | `major` | web-dom-css | javascript, typescript | Multiple access of same DOM element should be limited | Cache the DOM element reference in a local const variable and reuse it. |
| `GCI12` | GCI12 | approved | `major` | web-dom-css | javascript, typescript | Multiple style changes should be batched | Batch style updates using CSS classes (classList.add) or a single cssText / Object.assign(el.style, ...) call. |
| `GCI13` | GCI13 | approved | `major` | network-payload | typescript, javascript | API collections should be preferred with pagination | Return a paginated response object and accept page/limit/cursor query parameters. |
| `GCI22` | GCI22 | in-progress | `minor` | algorithm-cpu | javascript, typescript, rust | Avoid calling helper methods for trivial basic operations | Use direct language operators or lightweight primitives instead of extra calls. |
| `GCI22` | GCI22 (deprecated in PHP) | deprecated | `minor` | algorithm-cpu | php | Use of methods for basic operations | Use direct comparison operators where measurable. |
| `GCI24` | GCI24 | approved | `major` | database-sql | javascript, typescript, python, sql | Returned SQL results should be limited | Add LIMIT / FETCH FIRST N ROWS ONLY / pagination to constrain returned rows. |
| `GCI24` | GCI24 | in-progress | `major` | database-sql | java, php, csharp, rust, kotlin | Returned SQL results should be limited | Apply LIMIT, FETCH FIRST, TOP, or Pageable constraints to SELECT queries. |
| `GCI25` | GCI25 | approved | `minor` | web-dom-css | javascript, typescript | Images should not have an empty source attribute | Provide a valid non-empty image URL/import in src or omit the <img> element until ready. |
| `GCI25` | GCI25 | in-progress | `minor` | web-dom-css | html | Images should not have an empty source attribute | Set a valid src attribute or remove unused <img> tags. |
| `GCI26` | GCI26 | approved | `minor` | web-dom-css | javascript, typescript | Shorthand CSS notations should be used to reduce stylesheets size | Consolidate 4-side properties into shorthand notations like margin, padding, border, or font. |
| `GCI26` | GCI26 | in-progress | `minor` | web-dom-css | css, html | Shorthand CSS notations should be used to reduce stylesheets size | Use CSS shorthand properties (margin: a b c d; padding: a b c d;) whenever setting all four sides. |
| `GCI27` | GCI27 | approved | `minor` | algorithm-cpu | java | Use System.arraycopy to copy arrays | Replace manual copy loops with System.arraycopy(...) or Arrays.copyOf(...). |
| `GCI28` | GCI28 | approved | `minor` | error-handling | java | Optimize read file exceptions | Validate file existence and null paths upfront (Files.exists(path)) before opening the stream. |
| `GCI29` | GCI29 | approved | `major` | web-dom-css | javascript, typescript | CSS animations should be avoided | Remove non-essential animations or limit them to GPU-composited opacity/transform with prefers-reduced-motion. |
| `GCI29` | GCI29 | in-progress | `major` | web-dom-css | css, html | CSS animations should be avoided | Avoid unnecessary animations, stick to transform/opacity, and respect @media (prefers-reduced-motion: reduce). |
| `GCI30` | GCI30 | approved | `minor` | web-dom-css | javascript, typescript | Print stylesheet should be provided | Provide a <link rel="stylesheet" media="print" ...> or @media print stylesheet hiding decorative elements. |
| `GCI30` | GCI30 | in-progress | `minor` | web-dom-css | html | Print stylesheet should be provided | Add <link rel="stylesheet" media="print" href="print.css"> or an @media print block. |
| `GCI31` | GCI31 | approved | `minor` | network-payload | javascript, typescript | Lighter formats should be used for image files | Convert raster assets to WebP or AVIF, and vector graphics to optimized SVG. |
| `GCI31` | GCI31 | in-progress | `minor` | network-payload | html, css, dart | Lighter formats should be used for image files | Prefer .webp, .avif, or .svg over .jpg/.png/.bmp/.gif. |
| `GCI32` | GCI32 | approved | `minor` | memory-leak | java | Initialize builder/buffer with the appropriate size | Pass an estimated capacity (e.g. new StringBuilder(expectedSize)) when constructing builders used in loops. |
| `GCI35` | GCI35 (also PR #456 validation) (PR #456) | approved | `minor` | error-handling | php, python | Avoid using try-catch statement with file open operation in try block | Check file existence upfront using os.path.isfile()/Path.is_file() (Python) or file_exists() (PHP). |
| `GCI35` | GCI35 | in-progress | `minor` | error-handling | javascript, typescript, rust | Avoid using try-catch statement with file open operation in try block | Verify file existence via fs.existsSync() or Path::exists() before opening when missing files are expected. |
| `GCI36` | GCI36 | approved | `major` | network-payload | javascript, typescript | Autoplay should be avoided for video and audio content | Remove autoplay/autoPlay and set preload="none" on <video> and <audio> elements. |
| `GCI36` | GCI36 | in-progress | `major` | network-payload | html | Autoplay should be avoided for video and audio content | Remove autoplay and specify preload="none" on media tags. |
| `GCI66` | GCI66 | in-progress | `minor` | memory-leak | rust | Prefer lightweight string/char literals over unnecessary heap String allocations | Use &'static str slices or char literals ('x') in pattern methods like contains/split/starts_with. |
| `GCI66` | GCI66 (deprecated in PHP) | deprecated | `minor` | algorithm-cpu | php | Avoid using double quote ("), prefer using simple quote (') | Use single quotes for literal strings without interpolation. |
| `GCI67` | GCI67 | approved | `minor` | algorithm-cpu | php | Use ++$i instead of $i++ | Use pre-increment (++$i) in for-loop increments and standalone increment statements. |
| `GCI67` | GCI67 | in-progress | `minor` | algorithm-cpu | javascript, typescript | Use ++i instead of i++ | Prefer ++i in standalone loop steps. |
| `GCI67` | GCI67 (deprecated in Java) | deprecated | `minor` | algorithm-cpu | java | Use ++i instead of i++ | No change needed in Java. |
| `GCI69` | GCI69 | approved | `minor` | algorithm-cpu | csharp, java, php | Do not call a function when declaring a for-type loop | Evaluate the function once before the loop and store the bound in a local variable. |
| `GCI69` | GCI69 | in-progress | `minor` | algorithm-cpu | javascript, typescript, rust, kotlin | Do not call a function in a loop condition | Hoist invariant loop bounds into a local variable outside the loop. |
| `GCI72` | GCI72 | approved | `minor` | database-sql | csharp, java, php, python | Avoid SQL request in loop | Consolidate queries into a single batch query using IN (...), JOIN, or bulk insert/update statements. |
| `GCI72` | GCI72 | in-progress | `minor` | database-sql | javascript, typescript, rust, kotlin, go, ruby, dart | Avoid SQL request in loop | Batch database queries outside loops using WHERE id IN (...) or bulk APIs. |
| `GCI74` | GCI74 | approved | `minor` | database-sql | java, php, python, sql | Don't use the query SELECT * FROM | Explicitly list only the required columns in the SELECT clause. |
| `GCI74` | GCI74 (PR #374) (PR #374) | open-pr | `minor` | database-sql | kotlin | Don't use the query SELECT * FROM | Specify explicit column names in SQL SELECT statements. |
| `GCI74` | GCI74 (RULES.md / AvoidFullSQLRequest) | in-progress | `minor` | database-sql | javascript, typescript, csharp, rust, go, c, cpp, ruby | Don't use the query SELECT * FROM | Replace SELECT * with an explicit projection of required columns. |
| `GCI75` | GCI75 | approved | `minor` | memory-leak | csharp | Don't concatenate strings in loops | Use System.Text.StringBuilder inside the loop and call .ToString() once afterward. |
| `GCI76` | GCI76 | approved | `minor` | memory-leak | java | Avoid usage of static collections | Use scoped instance fields, immutable collections (List.of/Map.of), or a bounded cache/singleton. |
| `GCI77` | GCI77 | approved | `minor` | algorithm-cpu | java | Avoid using Pattern.compile() in a non-static context | Hoist Pattern.compile(...) into a private static final constant field. |
| `GCI78` | GCI78 | approved | `minor` | database-sql | java | Don't set constant parameter in batch update | Inline constant values directly into the SQL template and bind only per-row variable parameters. |
| `GCI79` | GCI79 | approved | `minor` | memory-leak | java, dart | Free resources with try-with-resources / dispose | Wrap AutoCloseable allocations in try-with-resources (`try (...)`) or call `dispose()`/`close()` cleanly. |
| `GCI81` | GCI81 | approved | `minor` | memory-leak | csharp | Specify struct layout | Annotate structs with [StructLayout(LayoutKind.Auto)] unless interop requires Sequential. |
| `GCI82` | GCI82 | approved | `minor` | algorithm-cpu | csharp, java | Variable can be made constant | Declare immutable primitive/string variables initialized with constant expressions as const (C#) or final (Java). |
| `GCI82` | GCI82 | in-progress | `minor` | algorithm-cpu | javascript, typescript, php, rust | Variable can be made constant / immutable | Use const (JS/TS/Rust) or immutable let bindings instead of mutable declarations. |
| `GCI83` | GCI83 | approved | `major` | algorithm-cpu | csharp | Replace Enum ToString() with nameof | Replace unformatted enum ToString() calls with nameof(...). |
| `GCI84` | GCI84 | approved | `major` | error-handling | csharp | Avoid async void methods | Change return type from async void to async Task. |
| `GCI85` | GCI85 | approved | `major` | algorithm-cpu | csharp | Make type sealed | Mark non-inherited concrete classes with the sealed keyword. |
| `GCI86` | GCI86 | approved | `major` | memory-leak | csharp | GC.Collect should not be called | Remove manual GC.Collect() calls and let the runtime collector schedule collections. |
| `GCI87` | GCI87 | approved | `major` | algorithm-cpu | csharp | Use collection indexer instead of LINQ First/Last/ElementAt | Use direct indexing (list[0], list[^1], list[idx]) on arrays and List/IList collections. |
| `GCI88` | GCI88 | approved | `major` | memory-leak | csharp | Dispose resource asynchronously | Use await using for IAsyncDisposable resources inside async methods. |
| `GCI89` | GCI89 | approved | `major` | memory-leak | python | Avoid suspect unlimited cache size | Replace @cache / maxsize=None with @lru_cache(maxsize=128) or an explicit bounded maxsize. |
| `GCI90` | GCI90 | approved | `major` | algorithm-cpu | csharp | Use Cast instead of Select to cast | Replace .Select(x => (Type)x) with .Cast<Type>(). |
| `GCI91` | GCI91 | approved | `major` | algorithm-cpu | csharp | Use Where before OrderBy / Use filter before sorted | Filter elements with .Where(...) before calling .OrderBy(...). |
| `GCI91` | GCI91 | in-progress | `major` | algorithm-cpu | java, python | Use filter before sorted | Apply .filter(...) (Java Stream) or filter comprehension/iterator (Python) before .sorted() / sorted(). |
| `GCI92` | GCI92 | approved | `minor` | algorithm-cpu | csharp | Use string.Length instead of comparison with empty string | Use s.Length == 0 (or string.IsNullOrEmpty(s)) instead of comparing with "". |
| `GCI93` | GCI93 | approved | `minor` | algorithm-cpu | csharp | Return Task directly | Remove async and return the awaited Task directly. |
| `GCI94` | GCI94 | approved | `minor` | algorithm-cpu | java | Use orElseGet instead of orElse | Replace .orElse(methodCall()) with lazy .orElseGet(() -> methodCall()). |
| `GCI95` | GCI95 | in-progress | `minor` | database-sql | java | Avoid querying SQL columns that are not used | Remove unused columns from the SELECT projection list. |
| `GCI95-CS` | GCI95 (PR #399) (PR #399) | open-pr | `minor` | algorithm-cpu | csharp | Use 'is' operator instead of 'as' operator and null check | Replace `var x = obj as Type; if (x != null)` with `if (obj is Type x)`. |
| `GCI96` | GCI96 | approved | `minor` | ai-compute | python | Pandas - Avoid reading unnecessary columns in CSV files | Pass usecols=[...] to pd.read_csv() to load only the needed columns. |
| `GCI97` | GCI97 | approved | `minor` | algorithm-cpu | python | Use multiplication instead of math.pow() or exponentiation for squaring | Replace x ** 2 or math.pow(x, 2) with x * x. |
| `GCI98` | GCI98 | in-progress | `minor` | error-handling | java | Avoid raising RuntimeExceptions when a check is possible | Guard with explicit precondition checks (obj != null, idx < len) instead of catching RuntimeException. |
| `GCI99` | GCI99 | approved | `minor` | ai-compute | python | Avoid CSV format and prefer compressed columnar format like Parquet | Use Parquet (read_parquet / to_parquet) or Feather/Arrow for large analytical datasets. |
| `GCI99` | GCI99 | in-progress | `minor` | ai-compute | java, php, javascript, typescript, csharp, rust | Avoid CSV format for large data I/O and prefer compressed formats like Parquet | Prefer compressed binary columnar formats such as Apache Parquet or Arrow. |
| `GCI100` | GCI100 | approved | `minor` | ai-compute | python | PyTorch - Wrap inference in torch.no_grad() | Wrap evaluation/inference loops inside `with torch.no_grad():` or `with torch.inference_mode():`. |
| `GCI101` | GCI101 | approved | `minor` | ai-compute | python | AI - Disable bias in convolutional layers followed by BatchNorm | Set bias=False on Conv1d/Conv2d/Conv3d layers immediately followed by BatchNorm. |
| `GCI102` | GCI102 | approved | `minor` | ai-compute | python | AI - Use pinned memory on PyTorch DataLoader when using GPU | Pass pin_memory=True to torch.utils.data.DataLoader when training/inferring on GPU. |
| `GCI103` | GCI103 | approved | `minor` | memory-leak | python | Don't use .items() on dict when only keys or values are needed | Iterate over dict directly (or .keys()) if only keys are used, or .values() if only values are used. |
| `GCI104` | GCI104 | approved | `minor` | ai-compute | python | PyTorch - Create tensors directly from Torch instead of NumPy | Use native PyTorch constructors such as torch.rand(), torch.zeros(), or torch.ones() directly. |
| `GCI105` | GCI105 | approved | `minor` | memory-leak | python | Python string concatenation - use join() or f-strings instead of += | Collect parts and call ''.join(parts) or format with f-strings. |
| `GCI106` | GCI106 | approved | `minor` | algorithm-cpu | python | Avoid scalar square root operations inside loops | Vectorize by passing a NumPy array directly to numpy.sqrt(array). |
| `GCI107` | GCI107 | approved | `minor` | ai-compute | python | Avoid iterative matrix operations in nested Python loops | Use vectorized operations such as np.dot(A, B), A @ B, or Pandas/TensorFlow built-ins. |
| `GCI108` | GCI108 | approved | `minor` | algorithm-cpu | python | Prefer collections.deque.appendleft over list.insert(0, ...) | Use collections.deque and call .appendleft(val) for frequent front insertions. |
| `GCI109` | GCI109 | approved | `info` | error-handling | python | Avoid using exceptions for control flow | Use dict.get(), `in`, getattr(obj, name, default), next(it, default), or bounds checks. |
| `GCI110` | GCI110 | approved | `minor` | memory-leak | python | Avoid wildcard imports in Python (from module import *) | Import only explicitly needed symbols (`from module import foo, bar`). |
| `GCI111` | GCI111 | approved | `minor` | algorithm-cpu | python | Avoid eager string formatting in logging calls | Pass format strings and args lazily: logging.debug('hello %s', name). |
| `GCI112` | GCI112 | approved | `minor` | memory-leak | python | Reduce memory footprint of dataclasses with slots=True | Use @dataclass(slots=True) (Python 3.10+) or define __slots__. |
| `GCI113` | GCI113 | in-progress | `minor` | ai-compute | python | Prefer XGBoost to RandomForest for tabular classification/regression | Evaluate replacing sklearn RandomForestClassifier/Regressor with xgboost.XGBClassifier/XGBRegressor. |
| `GCI114` | GCI114 | in-progress | `minor` | algorithm-cpu | python | Avoid range(len()) pattern; prefer direct iteration or enumerate() | Iterate directly (`for item in seq:`) or use `for i, item in enumerate(seq):`. |
| `GCI115` | GCI115 | in-progress | `minor` | algorithm-cpu | python | Use list comprehension instead of for-loop append in simple iterations | Replace `res = []; for x in it: res.append(expr)` with `[expr for x in it]`. |
| `GCI203` | GCI203 | approved | `minor` | network-payload | python | Detect unoptimized image formats (prefer SVG/WebP) | Prefer lightweight vector SVG or WebP/AVIF formats where appropriate. |
| `GCI203` | GCI203 (PR #324) (PR #324) | open-pr | `minor` | network-payload | java | Detect unoptimized image formats in Java | Use .svg or .webp/.avif image assets when possible. |
| `GCI203` | GCI203 | in-progress | `minor` | network-payload | php, csharp, rust | Detect unoptimized image formats | Use SVG for icons/illustrations and WebP/AVIF for photos. |
| `GCI404` | GCI404 | approved | `minor` | memory-leak | python | Use generator comprehension instead of list comprehension in for-loop declaration | Use parentheses `(expr for ...)` so values are yielded lazily one at a time. |
| `GCI500` | GCI500 | approved | `minor` | mobile-battery | java, kotlin | Batch: Sensor Coalesce (specify maxReportLatencyUs) | Pass a positive maxReportLatencyUs (4th argument) to allow hardware FIFO batching. |
| `GCI501` | GCI501 | approved | `minor` | mobile-battery | java, kotlin | Batch: Job Coalesce (prefer JobScheduler/WorkManager) | Use JobScheduler or WorkManager to batch background operations during charging/unmetered windows. |
| `GCI502` | GCI502 | approved | `critical` | mobile-battery | java, kotlin | Bottleneck: Internet in the loop | Batch requests outside loops or use push notifications / bulk endpoints. |
| `GCI503` | GCI503 | approved | `minor` | mobile-battery | java, kotlin | Bottleneck: Wifi Multicast Lock leakage | Ensure multicastLock.release() is always called when multicast traffic is no longer needed. |
| `GCI504` | GCI504 | approved | `minor` | network-payload | java, kotlin | Bottleneck: Uncompressed data transmission | Wrap connection.getOutputStream() in GZIPOutputStream when uploading payloads. |
| `GCI505` | GCI505 | approved | `major` | mobile-battery | java, kotlin, javascript, typescript, swift, xml | Idleness: Keep Screen On | Allow the OS idle timer to dim and lock the screen automatically. |
| `GCI506` | GCI506 | approved | `major` | mobile-battery | java, kotlin | Idleness: Keep Screen On (setFlags) | Remove FLAG_KEEP_SCREEN_ON from window flags. |
| `GCI507` | GCI507 | approved | `major` | mobile-battery | java, kotlin, xml | Idleness: Keep CPU On (PARTIAL_WAKE_LOCK) | Avoid wake locks unless strictly essential; schedule deferrable background tasks via WorkManager. |
| `GCI508` | GCI508 | approved | `major` | mobile-battery | java, kotlin | Idleness: Durable Wake Lock (acquire without timeout) | Always pass an explicit safety timeout: wakeLock.acquire(timeoutMs). |
| `GCI509` | GCI509 | approved | `major` | mobile-battery | java, kotlin, swift | Idleness: Rigid Alarm / Unbatched Timer | Use setInexactRepeating() on Android or set timer.tolerance > 0 on iOS Timer. |
| `GCI510` | GCI510 | approved | `minor` | mobile-battery | java, kotlin | Idleness: Continuous Rendering (GLSurfaceView) | Set GLSurfaceView.RENDERMODE_WHEN_DIRTY and call requestRender() only on state changes. |
| `GCI511` | GCI511 | approved | `major` | mobile-battery | java, kotlin | Idleness: Keep Voice Awake | Call voiceSession.setKeepAwake(false) so the CPU can sleep when idle. |
| `GCI512` | GCI512 | approved | `critical` | mobile-battery | java, kotlin | Leakage: Camera Leak | Pair Camera.open() with camera.release() in lifecycle pause/cleanup callbacks. |
| `GCI512-SWIFT` | GCI512 / EC512 (PR #291) (PR #291) | open-pr | `critical` | mobile-battery | swift | Leakage: Camera Leak (AVCaptureSession) | Ensure captureSession?.stopRunning() is called when leaving the screen or entering background. |
| `GCI513` | GCI513 | approved | `minor` | mobile-battery | java, kotlin, swift | Leakage: Location Leak | Pair location updates start calls with removeUpdates() (Android) or stopUpdatingLocation() (iOS). |
| `GCI514` | GCI514 | approved | `major` | mobile-battery | java, kotlin, swift | Leakage: SensorManager / CMMotionManager Leak | Unregister listeners with unregisterListener() (Android) or stop*Updates() (iOS) on pause/cleanup. |
| `GCI515` | GCI515 | approved | `major` | mobile-battery | java, kotlin, swift | Leakage: Media Leak (MediaRecorder / AVAudioRecorder) | Call release() (Android) or stop() (iOS) as soon as recording completes. |
| `GCI516` | GCI516 | approved | `major` | mobile-battery | java, kotlin | Leakage: Media Leak (MediaPlayer) | Call mediaPlayer.release() in cleanup / lifecycle teardown. |
| `GCI517` | GCI517 | approved | `major` | mobile-battery | java, kotlin | Optimized API: Fused Location | Migrate from android.location to com.google.android.gms.location.FusedLocationProviderClient. |
| `GCI518` | GCI518 | approved | `major` | mobile-battery | java, kotlin | Optimized API: Bluetooth Low-Energy | Use android.bluetooth.le.* APIs whenever BLE is supported. |
| `GCI519` | GCI519 | approved | `info` | mobile-battery | java, kotlin, swift, xml | Power: Charge Awareness | Monitor ACTION_POWER_CONNECTED/BATTERY_LOW (Android) or UIDevice.batteryLevel/batteryState (iOS). |
| `GCI520` | GCI520 | approved | `info` | mobile-battery | java, kotlin, swift, xml | Power: Save Mode Awareness | Check PowerManager.isPowerSaveMode() (Android) or ProcessInfo.processInfo.isLowPowerModeEnabled (iOS). |
| `GCI521` | GCI521 | approved | `minor` | mobile-battery | java, kotlin | Sobriety: Thrifty Motion Sensor | Prefer Sensor.TYPE_GEOMAGNETIC_ROTATION_VECTOR when gyroscope precision isn't strictly required. |
| `GCI522` | GCI522 | approved | `minor` | mobile-battery | java, kotlin, javascript, typescript, swift, dart | Sobriety: Brightness Override | Remove BRIGHTNESS_OVERRIDE_FULL / UIScreen.main.brightness / Brightness.setSystemBrightnessAsync overrides. |
| `GCI523` | GCI523 | approved | `major` | mobile-battery | java, kotlin, javascript, typescript, dart | Sobriety: Thrifty Geolocation (minTime / enableHighAccuracy) | Set minTime > 0 (Android) or enableHighAccuracy: false (Web/RN) unless pinpoint precision is required. |
| `GCI524` | GCI524 | approved | `major` | mobile-battery | java, kotlin, swift | Sobriety: Thrifty Geolocation Criteria | Use Criteria.POWER_LOW via getBestProvider (Android) or reduced desiredAccuracy / requestLocation() (iOS). |
| `GCI525` | GCI525 | approved | `major` | mobile-battery | java, kotlin | Sobriety: Thrifty BLE (setAdvertiseMode) | Use AdvertiseSettings.ADVERTISE_MODE_LOW_POWER. |
| `GCI526` | GCI526 | approved | `major` | mobile-battery | java, kotlin | Sobriety: Thrifty BLE (requestConnectionPriority) | Use BluetoothGatt.CONNECTION_PRIORITY_LOW_POWER when low latency isn't critical. |
| `GCI527` | GCI527 | approved | `minor` | mobile-battery | java, kotlin | Sobriety: Thrifty Geolocation (minDistance) | Specify a positive minDistance (e.g., 10.0f meters) in requestLocationUpdates(). |
| `GCI528` | GCI528 | approved | `minor` | mobile-battery | java, kotlin | Sobriety: Vibration Free | Avoid programmatic Vibrator/VibratorManager.vibrate() calls unless functionally necessary. |
| `GCI528-SWIFT` | GCI528 / EC528 (PR #314) (PR #314) | open-pr | `minor` | mobile-battery | swift | Sobriety: Vibration Free (iOS Haptic Engine) | Remove non-essential haptic/vibration feedback triggers. |
| `GCI529` | GCI529 | approved | `minor` | mobile-battery | java, kotlin | Sobriety: Thrifty Notification | Remove setSound(), setVibrate(), and setVibrationPattern() from Notification builders/channels. |
| `GCI530` | GCI530 | approved | `major` | mobile-battery | java, kotlin, javascript, typescript, swift, dart | Sobriety: Torch Free | Avoid enabling torch mode programmatically unless the user explicitly requested flashlight functionality. |
| `GCI531` | GCI531 | approved | `major` | mobile-battery | java, kotlin | Sobriety: High Frame Rate | Keep Surface.setFrameRate at 60Hz or lower for regular UI content. |
| `GCI532` | GCI532 | approved | `minor` | network-payload | java, kotlin | Privacy: Google Tracker | Remove unneeded Google Analytics / Firebase Analytics trackers or opt for lightweight privacy-preserving metrics. |
| `GCI533` | GCI533 | approved | `major` | mobile-battery | swift | Location updates pause disabled | Keep pausesLocationUpdatesAutomatically = true (the energy-efficient default). |
| `GCI534` | GCI534 | approved | `major` | mobile-battery | swift | Motion Sensor Update Rate | Set accelerometerUpdateInterval, gyroUpdateInterval, deviceMotionUpdateInterval, or magnetometerUpdateInterval explicitly. |
| `GCI535` | GCI535 | in-progress | `major` | network-payload | javascript, typescript | Use native Intl.NumberFormat instead of external number formatting libraries | Replace external number formatting libraries with standard `new Intl.NumberFormat(...)`. |
| `GCI536` | GCI536 | in-progress | `major` | network-payload | javascript, typescript | Avoid polling without checking page visibility | Pause polling timers on `visibilitychange` when `document.visibilityState !== 'visible'`. |
| `GCI536-ANGULAR` | GCI536 (PR #406) (PR #406) | open-pr | `major` | web-dom-css | typescript | Angular component change detection strategy should be OnPush | Set `changeDetection: ChangeDetectionStrategy.OnPush` inside the @Component({...}) decorator. |
| `GCI540` | GCI540 | approved | `major` | mobile-battery | xml | Batch: Service Boot Time (XML) | Remove BOOT_COMPLETED receivers and schedule deferred startup work via WorkManager. |
| `GCI541` | GCI541 | approved | `major` | mobile-battery | xml | Idleness: Keep Screen On (XML) | Remove android:keepScreenOn="true" or set it to "false". |
| `GCI542` | GCI542 | approved | `major` | mobile-battery | xml | Idleness: Keep CPU On (XML WAKE_LOCK) | Remove WAKE_LOCK permission and prefer WorkManager / JobScheduler. |
| `GCI543` | GCI543 | approved | `major` | mobile-battery | xml | Power: Companion In Background (XML) | Avoid REQUEST_COMPANION_RUN_IN_BACKGROUND unless continuous companion sync is essential. |
| `GCI544` | GCI544 | approved | `major` | mobile-battery | xml | Power: Ignore Battery Optimizations (XML) | Remove REQUEST_IGNORE_BATTERY_OPTIMIZATIONS and rely on standard Android background APIs. |
| `GCI545` | GCI545 | approved | `info` | mobile-battery | xml | Power: Charge Awareness (XML) | Declare broadcast receivers for ACTION_POWER_CONNECTED / BATTERY_LOW or use WorkManager constraints. |
| `GCI546` | GCI546 | approved | `info` | mobile-battery | xml | Power: Save Mode Awareness (XML) | Register power save awareness or check PowerManager.isPowerSaveMode() to throttle background sync. |
| `GCI547` | GCI547 | approved | `major` | mobile-battery | xml | Sobriety: Dark UI (Bright Colors in XML) | Prefer darker UI palettes or semantic DayNight theme color attributes. |
| `GCI548` | GCI548 | approved | `major` | mobile-battery | xml | Sobriety: Dark UI (Light Theme in XML) | Use dark or DayNight themes instead of hardcoded *.Light themes. |
| `GCI549` | GCI549 | approved | `major` | memory-leak | xml | Sobriety: Hardware Acceleration (XML) | Set android:hardwareAccelerated="false" when complex GPU 2D rendering is not needed. |
| `GCI602` | GCI602 | approved | `info` | mobile-battery | swift | Charge Awareness (iOS Power Adaptation) | Adapt heavy background/network work using UIDevice.current.batteryState or ProcessInfo.processInfo.isLowPowerModeEnabled. |
| `GCI603` | GCI603 | approved | `major` | mobile-battery | swift | Animation Free (iOS UIKit / SwiftUI) | Audit UIView.animate, CABasicAnimation, withAnimation, and .animation() modifiers and remove non-essential ones. |
| `GCI604` | GCI604 (PR #453) (PR #453) | open-pr | `minor` | memory-leak | java | Avoid repeated ObjectMapper creation | Reuse a shared `private static final ObjectMapper` or inject a singleton Spring ObjectMapper bean. |
| `GCI605` | GCI605 (PR #454) (PR #454) | open-pr | `minor` | algorithm-cpu | java | Avoid eager log message construction | Use parameterized log placeholders (`LOGGER.info("Processing {}", user)`) instead of String.format or `+`. |
| `GCI606` | GCI606 (PR #455) (PR #455) | open-pr | `major` | network-payload | java, kotlin, go, ruby | Avoid HTTP calls inside loops | Use batch/bulk endpoints, request coalescing, or caching outside the loop. |
| `GCI620` | GCI620 (PR #402) (PR #402) | open-pr | `major` | algorithm-cpu | python | Avoid loop-invariant pure computations inside loops | Compute the invariant expression once before the loop and store it in a local variable. |
| `GCI1024` | GCI1024 (PR #398) (PR #398) | open-pr | `minor` | cloud-container | kubernetes | Kubernetes deployments should define livenessProbe and readinessProbe | Define both `livenessProbe` and `readinessProbe` on every container spec in Kubernetes workloads. |
| `GCI2536` | GCI2536 (PR #446 / GCI1234 PR #408) (PR #446) | open-pr | `major` | network-payload | javascript, typescript | Configure browserslist with a dedicated "production" target in package.json | Structure `browserslist` in package.json as an object with explicit `production` and `development` keys. |
| `CRJVM206` | CRJVM206 / GCI604 (PR #147 & PR #412) (PR #147) | open-pr | `minor` | database-sql | java | Avoid N+1 selects problem on Spring Data JPA repositories | Add `@EntityGraph(attributePaths = ...)` or a `@Query("SELECT ... JOIN FETCH ...")` on repository list methods. |
| `CRJVM207` | CRJVM207 (PR #170) (PR #170) | open-pr | `minor` | network-payload | java | Customer data must have end-of-life information (Cookie maxAge) | Explicitly call `cookie.setMaxAge(...)` on every newly created Cookie object. |
| `CRJVM-INDEX` | EC66 / CRJVM??? (PR #143) (PR #143) | open-pr | `minor` | database-sql | java | Persistence Java: avoid joins on non-indexed columns | Add `@Index(...)` or `@JoinTable(indexes = { @Index(...) })` on JPA association foreign keys. |
| `S6904` | S6904 | in-progress | `minor` | database-sql | java, kotlin | Avoid FetchType.EAGER for JPA collections (@OneToMany / @ManyToMany) | Use FetchType.LAZY (the JPA default for collection associations) instead of FetchType.EAGER. |
| `GCI-WEB-CSS-GROUP` | RULES.md #141 | in-progress | `minor` | web-dom-css | css | Group similar CSS declarations across selectors | Combine selectors sharing identical property blocks using comma-separated selectors or shared classes. |
| `GCI-WEB-DOM-LOOP` | RULES.md #145 | in-progress | `major` | web-dom-css | javascript, typescript | Avoid modifying the DOM while traversing it in a loop | Batch DOM insertions via DocumentFragment or construct HTML outside the loop before a single mount. |
| `GCI-WEB-IMG-RESIZE` | RULES.md #144 | in-progress | `minor` | network-payload | html, javascript, typescript | Avoid resizing oversized images browser-side via HTML attributes | Serve pre-scaled image variants (or responsive srcset) in WebP/AVIF matching rendered dimensions. |
| `GCI-WEB-SOCIAL` | RULES.md #140 | in-progress | `minor` | network-payload | html, javascript, typescript | Prefer direct share links instead of official social media widget scripts | Replace embedded social SDK scripts with simple lightweight static share anchor links. |
| `GCI-WEB-INLINE` | RULES.md #143 | in-progress | `minor` | network-payload | html | Outsource large inline CSS and JavaScript blocks from HTML | Move sizable CSS/JS blocks into external cacheable .css and .js files. |
| `GCI-WEB-DOM-HIDE` | RULES.md #146 | in-progress | `minor` | web-dom-css | javascript, typescript | Avoid hiding DOM elements dynamically via inline JS style manipulation | Avoid rendering unneeded DOM nodes or toggle a lightweight CSS utility class. |
| `GCI201` | creedengo-flutter GCI201 | in-progress | `major` | mobile-battery | dart | Flutter: Avoid unnecessary widget rebuilds or heavy allocations inside build() | Hoist controllers/futures to initState() or const widgets and split subtrees into smaller StatelessWidget classes. |
| `GCI202` | creedengo-flutter GCI202 | in-progress | `major` | memory-leak | dart | Flutter: Prefer ListView.builder / GridView.builder over eager child lists | Use lazy-building `ListView.builder` / `GridView.builder` so only visible viewport items are instantiated. |
| `GCI203-DART` | creedengo-flutter GCI203 | in-progress | `major` | mobile-battery | dart | Flutter: Avoid high-frequency Timer.periodic (< 1000ms) loops | Use Streams/ValueListenable events, increase timer intervals >= 1s, and cancel timers in `dispose()`. |
| `GCI531-DART` | creedengo-flutter GCI531 | in-progress | `major` | mobile-battery | dart | Flutter: Avoid unbounded AnimationController.repeat() loops | Gate animations behind `MediaQuery.disableAnimationsOf(context)`, bound duration, and dispose controllers. |
| `GCI532-DART` | creedengo-flutter GCI532 | in-progress | `minor` | network-payload | dart | Flutter: Reuse http.Client and prefer cached network images | Share a persistent `http.Client()` / `Dio` singleton and wrap remote media in `cached_network_image`. |
| `GCI534-DART` | creedengo-flutter GCI534 | approved | `critical` | mobile-battery | dart | Flutter: Camera / Media / Stream controller leak without dispose() or cancel() | Release every `CameraController`, `AnimationController`, `TextEditingController`, and subscription in `@override void dispose()`. |
| `GCI535-DART` | creedengo-flutter GCI535 | in-progress | `major` | network-payload | dart | Flutter: Avoid HTTP network requests inside loops | Coalesce payloads into batch endpoints or use `Future.wait` over grouped requests outside loops. |
| `GCI536-DART` | creedengo-flutter GCI536 | in-progress | `major` | mobile-battery | dart | Flutter: Avoid persistent WakelockPlus.enable() keep-screen-on overrides | Remove unnecessary `WakelockPlus.enable()` or always call `disable()` when the foreground task pauses. |
| `RS-01` | creedengo-rust needless_collect | in-progress | `minor` | memory-leak | rust | Rust: Avoid `.collect::<Vec<_>>().len()` or `.collect::<Vec<_>>().is_empty()` | Use `.count()` or `.next().is_none()` directly on the iterator with zero heap allocation. |
| `RS-02` | creedengo-rust blocking_in_async | in-progress | `major` | algorithm-cpu | rust | Rust: Avoid blocking `std::fs` or `std::thread::sleep` inside `async fn` | Use non-blocking `tokio::fs` / `tokio::time::sleep` or offload CPU work via `spawn_blocking`. |
| `RS-03` | creedengo-rust trivial_string_alloc | in-progress | `minor` | memory-leak | rust | Rust: Avoid temporary `.to_string()` / `.to_owned()` only to pass `&str` or compare | Borrow `&str` slices directly without cloning onto the heap. |
| `RS-04` | creedengo-rust unbuffered_file_io | in-progress | `minor` | algorithm-cpu | rust | Rust: Wrap `File` loops with `BufReader` / `BufWriter` to avoid syscall storms | Wrap file handles in `std::io::BufReader::new(f)` or `std::io::BufWriter::new(f)` before looping. |

## CAST Highlight Green Impact & Engineering Patterns (24 rules)

Official Reference: https://doc.casthighlight.com/greenpatterns/

| Rule ID | Ref / PR | Maturity | Severity | Issue Type | Languages | Rule Name | Suggested Fix |
|---|---|---|---|---|---|---|---|
| `CAST-01` | GreenIT_EmptyCatches | approved | `major` | error-handling | java, python, javascript, typescript, php, csharp, kotlin, cpp, ruby | Avoid empty catch / except blocks | Handle or log the exception explicitly, or replace exception-based control flow with precondition checks. |
| `CAST-02` | GreenIT_InstantiationInLoop | approved | `major` | memory-leak | java, javascript, typescript, csharp, php, kotlin, go, cpp, ruby | Avoid heavy object instantiations inside loops | Instantiate reusable helper objects (SimpleDateFormat, DecimalFormat, Gson, Random, HttpClient, Regex) once outside the loop. |
| `CAST-03` | GreenIT_OpenCloseFileInLoop | approved | `critical` | algorithm-cpu | java, python, javascript, typescript, php, csharp, kotlin, rust, go, c, cpp, ruby | Avoid opening or closing files inside loops | Open the file handle once before the loop and reuse/buffer reads or writes across iterations. |
| `CAST-04` | GreenIT_PrimitiveTypeWrapperInstanciation | approved | `minor` | memory-leak | java, javascript, typescript, kotlin | Prefer primitive literals over wrapper constructors (new Integer/String/Boolean) | Use literal initialization or static factory/primitive conversion (`"abc"`, `42`, `Integer.valueOf(...)`). |
| `CAST-05` | GreenIT_ToManyNestedLoop | approved | `major` | algorithm-cpu | java, python, javascript, typescript, php, csharp, kotlin, rust, go, c, cpp, ruby | Avoid deeply nested loops (3+ levels) | Pre-index lookup keys using a HashMap/Dictionary/Set or vectorized/set-based APIs to reduce complexity. |
| `CAST-06` | GreenIT_MissingWhereClause | approved | `major` | database-sql | sql, java, python, javascript, typescript, php, csharp, go, ruby | SQL: Avoid SELECT/UPDATE/DELETE queries without a WHERE clause | Add a selective WHERE clause (or explicit pagination LIMIT) to restrict processed rows. |
| `CAST-07` | GreenIT_NegativeComparison | approved | `minor` | database-sql | sql, java, python, javascript, typescript, php, csharp | SQL: Avoid negative comparisons (<>, !=, NOT IN, NOT LIKE) in WHERE clauses | Rewrite negative conditions into positive IN / range / EXISTS predicates where possible. |
| `CAST-08` | GreenIT_SQLComplexWhereClause | approved | `major` | database-sql | sql, java, python, javascript, typescript, php, csharp | SQL: Avoid applying functions on columns in WHERE clauses | Transform the literal value instead of the column, or use range comparisons / computed indexed columns. |
| `CAST-09` | GreenIT_SelectDistinct | approved | `minor` | database-sql | sql, java, python, javascript, typescript, php, csharp | SQL: Avoid unnecessary SELECT DISTINCT queries | Ensure unique join keys or replace DISTINCT with EXISTS / GROUP BY when deduplication is avoidable. |
| `CAST-10` | GreenIT_WhereClauseWithWildcards | approved | `major` | database-sql | sql, java, python, javascript, typescript, php, csharp | SQL: Avoid leading wildcards in LIKE patterns ('%...') | Use prefix search (`LIKE 'term%'`) or dedicated full-text search indexes. |
| `CAST-11` | GreenIT_WithoutPrimaryKeyTables | approved | `major` | database-sql | sql | SQL: Avoid CREATE TABLE definitions without a PRIMARY KEY | Define an explicit PRIMARY KEY constraint on every relational table. |
| `CAST-12` | GreenIT_Sql_Cursor | approved | `major` | database-sql | sql | SQL: Avoid iterative database CURSOR loops | Rewrite cursor loops as single set-based UPDATE / INSERT / MERGE / JOIN SQL statements. |
| `GO-01` | GreenIT Go Resource Leak | approved | `major` | memory-leak | go | Go: Always close `http.Response.Body` and `sql.Rows` with `defer *.Close()` | Add `defer resp.Body.Close()` / `defer rows.Close()` right after checking `err != nil`. |
| `GO-02` | GreenIT Go Unbounded HTTP Client | approved | `major` | error-handling | go | Go: Avoid default `http.Get`/`http.Post` without an explicit `http.Client{Timeout: ...}` | Reuse a bounded `&http.Client{Timeout: 10 * time.Second}` and pass a `context.WithTimeout`. |
| `GO-03` | GreenIT Go Loop Allocation & Sprintf | approved | `minor` | memory-leak | go | Go: Preallocate slices and avoid `fmt.Sprintf`/`+` string building inside loops | Preallocate slices via `make([]T, 0, len(in))` and use `strings.Builder` in hot loops. |
| `CPP-01` | GreenIT C++ Unbuffered std::endl | approved | `minor` | algorithm-cpu | cpp | C++: Replace `std::endl` with `'\n'` inside output loops | Use `'\n'` and flush explicitly only at buffer boundaries. |
| `CPP-02` | GreenIT C++ Pass By Value Container | approved | `minor` | memory-leak | cpp | C++: Pass STL containers (`std::string`, `std::vector`, `std::map`) by `const &` | Accept `const std::string&`, `std::string_view`, `const std::vector<T>&`, or `std::span<const T>`. |
| `CPP-03` | GreenIT C/C++ Heap Leak Risk | approved | `major` | memory-leak | c, cpp | C/C++: Prefer RAII smart pointers over unmanaged `new` / `malloc` | Use stack allocation, `std::unique_ptr` / `std::vector`, or match every `malloc` with `free`. |
| `CPP-04` | GreenIT C/C++ Power & Loop Regex | approved | `minor` | algorithm-cpu | c, cpp | C/C++: Avoid `pow(x, 2)` and `std::regex` construction inside hot loops | Replace `pow(x, 2)` with `x * x` and hoist `static const std::regex` outside loops. |
| `RB-01` | GreenIT Ruby N+1 Query | approved | `major` | database-sql | ruby | Ruby: Avoid ActiveRecord queries inside `.each`/`.map` loops | Eager-load associations with `.includes(...)` / `.preload(...)` or batch `.where(id: ids)`. |
| `RB-02` | GreenIT Ruby Unbounded All | approved | `major` | memory-leak | ruby | Ruby: Replace unbounded `.all.each` with `find_each` batched streaming | Use `.find_each(batch_size: 500)` / `.in_batches` with explicit `.select(...)`. |
| `RB-03` | GreenIT Ruby Unscoped File Open | approved | `minor` | error-handling | ruby | Ruby: Pass a block to `File.open(...) { \|f\| ... }` so descriptors close deterministically | Use block-scoped `File.open(path) do \|f\| ... end` or `File.read`. |
| `RB-04` | GreenIT Ruby String Concat Loop | approved | `minor` | memory-leak | ruby | Ruby: Avoid `+=` string concatenation inside loops | Use in-place `<<` or collect parts into an Array and call `.join`. |
| `CALLGRAPH-N1` | Cross-File Call-Graph N+1 | approved | `critical` | database-sql | java, python, javascript, typescript, php, csharp, go, ruby, kotlin, dart, rust | Cross-File N+1: Loop invokes helper function performing DB/HTTP/AI I/O in another file | Refactor helper into a batch API or pre-fetch required records once outside the loop. |

## Green Software Foundation (GSF) Green Patterns & Green AI (18 rules)

Official Reference: https://patterns.greensoftware.foundation

| Rule ID | Ref / PR | Maturity | Severity | Issue Type | Languages | Rule Name | Suggested Fix |
|---|---|---|---|---|---|---|---|
| `GSF-01` | use-async-instead-of-sync | approved | `major` | algorithm-cpu | javascript, typescript, python, java | Use asynchronous I/O and sleep instead of blocking synchronous calls | Use async non-blocking APIs (`fs.promises.readFile`, `asyncio.sleep`, non-blocking reactive I/O). |
| `GSF-02` | defer-offscreen-images | approved | `minor` | network-payload | html, javascript, typescript | Defer offscreen images using loading="lazy" | Add `loading="lazy"` (and `decoding="async"`) to below-the-fold <img> elements. |
| `GSF-03` | deprecate-gifs | approved | `minor` | network-payload | html, css, javascript, typescript | Deprecate animated GIFs in favor of video or WebP/AVIF | Replace `.gif` assets with muted looping WebM/MP4 `<video>` or animated `.webp`/`.avif`. |
| `GSF-04` | avoid-excessive-dom-size | approved | `minor` | web-dom-css | html | Avoid excessive DOM size and deep element nesting | Flatten unnecessary wrapper elements and paginate or virtualize large lists. |
| `GSF-05` | avoid-chaining-critical-requests | approved | `minor` | web-dom-css | html | Defer non-critical render-blocking <script> tags | Add `defer`, `async`, or `type="module"` to external `<script>` elements. |
| `GSF-06` | rightsize-compute-to-match-utilization | approved | `minor` | cloud-container | kubernetes | Right-size Kubernetes container CPU/memory requests and limits | Define explicit `resources.requests` and `resources.limits` for CPU and memory on every container. |
| `GSF-07` | optimize-agent-orchestration-reduce-model-calls | approved | `major` | ai-compute | python, javascript, typescript, java, rust | Avoid calling AI/LLM inference APIs inside loops | Batch inputs into consolidated prompts, cache identical queries, or use lightweight local rules/models first. |
| `GSF-08` | avoid-tracking-unnecessary-data | approved | `minor` | network-payload | html, javascript, typescript | Avoid heavy third-party analytics and tracking scripts | Remove unnecessary tracking SDKs or replace with minimal privacy-friendly server-side metrics. |
| `GSF-09` | avoid-dead-code-bloat | in-progress | `info` | algorithm-cpu | java, python, javascript, typescript, php, csharp, go, ruby, kotlin, swift, dart, rust | Remove unused private/internal functions (dead code bloat) | Remove the dead helper function or wire it cleanly where needed. |
| `CI-01` | GSF CI Concurrency Cancellation | approved | `minor` | cloud-container | kubernetes | CI Workflow: Set `concurrency: cancel-in-progress: true` | Add `concurrency: { group: ..., cancel-in-progress: true }` or GitLab `interruptible: true`. |
| `CI-02` | GSF CI Toolchain Caching | approved | `minor` | network-payload | kubernetes | CI Workflow: Cache language toolchains and dependencies | Enable `cache:` on `actions/setup-*`, `actions/cache`, or `Swatinem/rust-cache`. |
| `HELM-01` | GSF Helm Replica & Autoscaling | approved | `major` | cloud-container | kubernetes | Helm Chart: Bound static `replicaCount` and enable autoscaling/limits | Set minimal `replicaCount`, enable `autoscaling.enabled: true`, and define `resources.limits`. |
| `TF-01` | GSF Rightsize IaC Compute | approved | `major` | cloud-container | terraform | Terraform: Avoid oversized compute/DB instances or missing Spot/preemptible config | Rightsize to ARM64/Graviton (`t4g`/`m7g`/`c7g`) or enable Spot/preemptible capacity. |
| `TF-02` | GSF Ephemeral Dev Environments | approved | `minor` | cloud-container | terraform | Terraform: Add auto-shutdown schedule/TTL on non-production compute | Attach auto-stop schedules, scale-to-zero, or `count`/`for_each` toggles. |
| `TF-04` | GSF Efficient Storage & Carbon-Aware Region | approved | `info` | cloud-container | terraform | Terraform: Upgrade legacy `gp2` EBS volumes to `gp3` and prefer clean cloud regions | Set `type = "gp3"` and move latency-tolerant workloads to low-carbon regions (`eu-north-1`, `eu-west-3`). |
| `AI-01` | GSF / Green AI DataLoader | approved | `minor` | ai-compute | python | PyTorch AI: Set `num_workers > 0` and `pin_memory=True` on GPU `DataLoader` | Pass `num_workers=4, pin_memory=True, persistent_workers=True` when feeding GPU training/eval loops. |
| `AI-02` | GSF / Green AI Optimizer & AMP | approved | `info` | ai-compute | python | PyTorch AI: Pass `set_to_none=True` in `optimizer.zero_grad()` and prefer mixed precision | Call `optimizer.zero_grad(set_to_none=True)` and wrap forward passes in `torch.amp.autocast(...)`. |
| `AI-03` | Green AI / EcoLogits Bounded Tokens | approved | `major` | ai-compute | python, javascript, typescript | LLM API: Always set explicit `max_tokens` / `max_new_tokens` budget on model generation | Always specify an explicit `max_tokens=...` / `max_new_tokens=...` ceiling matching downstream task needs. |

## RGESN 2024 — General Framework for Ecodesign of Digital Services (7 rules)

Official Reference: https://ecoresponsable.numerique.gouv.fr/publications/referentiel-general-ecoconception/

| Rule ID | Ref / PR | Maturity | Severity | Issue Type | Languages | Rule Name | Suggested Fix |
|---|---|---|---|---|---|---|---|
| `RGESN-4.2` | RGESN 2024 Criterion 4.2 | approved | `minor` | web-dom-css | javascript, typescript, html | Avoid infinite scrolling; prefer explicit pagination | Use explicit pagination controls or a user-triggered 'Load more' button. |
| `RGESN-4.8` | RGESN 2024 Criterion 4.8 | approved | `minor` | network-payload | html, css | Limit downloaded web fonts and enforce font-display: swap | Limit custom font families, prefer system fonts or WOFF2 subsets, and include `font-display: swap`. |
| `RGESN-4.9` | RGESN 2024 Criterion 4.9 | approved | `minor` | network-payload | javascript, typescript | Debounce server requests triggered by rapid user input events | Debounce or throttle user input callbacks (e.g. >= 250ms) before triggering network calls. |
| `RGESN-6.2` | RGESN 2024 Criterion 6.2 | approved | `minor` | network-payload | javascript, typescript, python, java, php, csharp | Avoid disabling browser/proxy caching (no-store) on static responses | Set appropriate `Cache-Control: public, max-age=...` and `ETag` headers for static or semi-static responses. |
| `RGESN-7.2` | RGESN 2024 Criterion 7.2 | approved | `minor` | memory-leak | python, javascript, typescript, java, php, csharp, rust | Enforce data retention / TTL expiration on cached and persisted items | Always specify an explicit expiration TTL (`ex=...`, `setex`, `EX`) when storing ephemeral/cache records. |
| `RGESN-9.6` | RGESN 2024 Criterion 9.6 | approved | `minor` | ai-compute | python | Use model quantization/compression when loading large pretrained ML models | Specify lower precision or quantization (`torch_dtype=torch.float16`/`bfloat16`, `load_in_8bit`, `load_in_4bit`, or ONNX quantization). |
| `TF-03` | RGESN 7.2 IaC Storage Lifecycle | approved | `minor` | memory-leak | terraform | Terraform: Enforce lifecycle expiration / tiering on object storage buckets | Configure `lifecycle_rule` / `aws_s3_bucket_lifecycle_configuration` for object TTL expiration. |

## Green Web Foundation, W3C Web Sustainability Guidelines (WSG) & INR GR491 / CNUMR (9 rules)

Official References: https://www.w3.org/TR/web-sustainability-guidelines/ · https://github.com/cnumr/best-practices

| Rule ID | Ref / PR | Maturity | Severity | Issue Type | Languages | Rule Name | Suggested Fix |
|---|---|---|---|---|---|---|---|
| `GWF-01` | WSG 2.11 / 3.9 | approved | `info` | web-dom-css | css | Support system-first fonts and prefers-color-scheme in stylesheets | Include system font fallbacks, `font-display: swap`, and `@media (prefers-color-scheme: dark)` theming. |
| `GWF-02` | WSG 3.7 | approved | `minor` | network-payload | css, html | Avoid CSS @import waterfalls and lazy-load embedded iframes | Bundle CSS or use `<link rel="stylesheet">` instead of `@import`, and add `loading="lazy"` to `<iframe>`. |
| `GWF-03` | WSG 3.12 | approved | `minor` | network-payload | javascript, typescript | Avoid bloated legacy JS dependencies in package.json | Replace `moment` with `Intl.DateTimeFormat`/`dayjs`, `lodash` with native JS or `lodash-es`, and `request` with native `fetch`. |
| `WSG-2.9` | W3C WSG 2.9 / GR491 Media | approved | `major` | network-payload | html, javascript, typescript | Web Media: Disable default `autoplay` and `preload="auto"` on `<video>`/`<audio>` | Remove `autoplay`, set `preload="none"` (or `preload="metadata"`), and let the user initiate playback. |
| `WSG-3.2` | W3C WSG 3.2 Dead / Chatty Code | approved | `minor` | web-dom-css | javascript, typescript | Web JS/TS: Avoid synchronous `document.write()` and hot-loop `console.log` serialization | Use structured batch DOM templates (`DocumentFragment`) and strip debug logs from tight runtime loops. |
| `WSG-3.5` | W3C WSG 3.5 Third-Party Scripts | approved | `minor` | network-payload | html | HTML: Third-party scripts must load async/defer and prefer self-hosted assets | Audit whether the external script is necessary, self-host critical static scripts, and add `async`/`defer`. |
| `WSG-3.9` | Ecoscan asset pruning (legacy ID) | in-progress | `minor` | network-payload | html, css, javascript, typescript, xml | Prune unreferenced static media, fonts, and large unused asset files | Delete orphaned static media assets or verify whether they are dynamically referenced and ignore intentionally if external. |
| `WSG-4.3` | W3C WSG 4.3 / CNUMR Compression | approved | `minor` | network-payload | javascript, typescript, python | Backend/API: Enable Brotli/Gzip response compression on Express/FastAPI HTTP servers | Mount `compression()` (Node/Express/Fastify) or `GZipMiddleware` (FastAPI/Starlette) before route handlers. |
| `GR491-API` | INR GR491 / CNUMR API & GraphQL | approved | `major` | database-sql | javascript, typescript, python, rust, go | API/GraphQL: Restrict GraphQL query depth/complexity and disable production introspection | Attach query `depthLimit` / complexity validation rules, disable production introspection, and enable persisted queries. |

## Green Metrics Tool (Green Coding Solutions) (5 rules)

Official Reference: https://github.com/green-coding-solutions/green-metrics-tool

| Rule ID | Ref / PR | Maturity | Severity | Issue Type | Languages | Rule Name | Suggested Fix |
|---|---|---|---|---|---|---|---|
| `GMT-01` | GMT Container Hygiene | approved | `minor` | cloud-container | dockerfile | Dockerfile: pin base image tags, add HEALTHCHECK, and clean package caches | Pin immutable image tags, pass `--no-install-recommends` + clean `/var/lib/apt/lists/*`, and define a `HEALTHCHECK`. |
| `GMT-02` | GMT Compose & Usage Scenario Hygiene | approved | `minor` | cloud-container | kubernetes | Container YAML: pin image tags and define healthcheck / memory limits | Pin container image versions, add `healthcheck` (with `start_period`/`interval`), and bound memory (`mem_limit` / `resources.limits`). |
| `GMT-03` | GMT Idle Polling Hygiene | approved | `major` | algorithm-cpu | shell, python, java, rust, javascript, typescript, go, c, cpp, ruby | Avoid tight sub-second busy-wait sleep loops | Use event-driven signals, condition variables, inotify/webhooks, or exponential backoff instead of busy-wait polling. |
| `GMT-04` | GMT Orphan Module Hygiene | in-progress | `minor` | cloud-container | javascript, typescript, python, rust, go, ruby, php | Remove orphan source module never imported across repository | Wire the module into an active entrypoint or delete the obsolete source file. |
| `CI-03` | GMT CI Trigger Scope Hygiene | approved | `info` | cloud-container | kubernetes | CI Workflow: Exclude non-code docs with `paths-ignore` | Add `paths-ignore: ['**.md', 'docs/**']` on push/PR triggers or reduce cron frequency. |

## AWS Well-Architected Sustainability Pillar & Checkov IaC (4 rules)

Official Reference: https://docs.aws.amazon.com/wellarchitected/latest/sustainability-pillar/sustainability-pillar.html

| Rule ID | Ref / PR | Maturity | Severity | Issue Type | Languages | Rule Name | Suggested Fix |
|---|---|---|---|---|---|---|---|
| `AWS-SUS02-K8S` | AWS SUS02 capacity review | approved | `major` | cloud-container | kubernetes | Kubernetes multi-replica workload needs a scaling policy review | Review rendered resources with `ecoscan capacity` and check idle time, resilience and powered hosts with `measure --operations`. |
| `AWS-SUS03-ARM` | AWS SUS03 Graviton ARM64 Silicon | approved | `minor` | cloud-container | terraform | Terraform: Prefer `arm64` / Graviton (`t4g`, `m7g`, `c7g`, `architectures = ["arm64"]`) compute | Set `architectures = ["arm64"]` on Lambda/ECS tasks and select `t4g`/`m7g`/`c7g` EKS node instance types. |
| `AWS-SUS04-LOGS` | AWS SUS04 / Checkov CKV_AWS_338 | approved | `major` | memory-leak | terraform | Terraform: Enforce finite `retention_in_days` on CloudWatch Log Groups (avoid infinite storage) | Set an explicit bounded lifecycle such as `retention_in_days = 30` or `90` on `aws_cloudwatch_log_group`. |
| `AWS-SUS04-NET` | AWS SUS04 Network / NAT Waste | approved | `minor` | network-payload | terraform | Terraform: Pair VPC NAT Gateways with S3/DynamoDB Gateway Endpoints to cut routing energy | Provision zero-cost `aws_vpc_endpoint` (Gateway type for `s3`/`dynamodb`) alongside NAT Gateways or consolidate non-prod NATs. |
