use crate::engine::common::{
    analyze_common_c_style_extensions, check_unoptimized_svg, contains_heavy_image_ext,
    detect_multiple_if_else_chains, find_substring_col, is_select_star_sql,
    is_unbounded_select_sql, AnalysisContext, CLexed,
};
use regex::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;

static REPO_CALL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b([a-zA-Z_][a-zA-Z0-9_]*[Rr]epository)\s*\.\s*([a-zA-Z_][a-zA-Z0-9_]*)\s*\(")
        .unwrap()
});
static FOR_COND_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bfor\s*\([^;]*;([^;]+);").unwrap());
static WHILE_COND_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bwhile\s*\(([^)]+)\)").unwrap());
static SIZE_CALL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*(size|length)\s*\(\s*\)").unwrap());
static ANY_CALL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b([a-zA-Z_][a-zA-Z0-9_]*)\s*\(").unwrap());
static CREATE_STMT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*createStatement\s*\(\s*\)").unwrap());
static ARRAY_COPY_ASSIGN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b([a-zA-Z_][a-zA-Z0-9_]*)\s*\[\s*([a-zA-Z_][a-zA-Z0-9_]*)\s*\]\s*=\s*([a-zA-Z_][a-zA-Z0-9_]*)\s*\[\s*([a-zA-Z_][a-zA-Z0-9_]*)\s*\]").unwrap()
});
static SB_EMPTY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bnew\s+(StringBuilder|StringBuffer)\s*\(\s*\)").unwrap());
static SQL_EXEC_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\.\s*(executeQuery|executeUpdate|execute|createQuery|createNativeQuery|queryForObject|queryForList|query|update)\s*\(").unwrap()
});
static STATIC_COLLECTION_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bstatic\b[^;]*\b(List|Set|Map|Collection|ArrayList|HashSet|HashMap|LinkedList|TreeMap|TreeSet)\b[^;]*=\s*new\s+").unwrap()
});
static PATTERN_COMPILE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bPattern\s*\.\s*compile\s*\(").unwrap());
static BATCH_SET_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"\.\s*set(Int|Long|Double|Float|Short|Byte|Boolean|String)\s*\(\s*\d+\s*,\s*([^,)]+)\)"#,
    )
    .unwrap()
});
static AUTOCLOSEABLE_NEW_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bnew\s+(FileInputStream|FileOutputStream|FileReader|FileWriter|BufferedReader|BufferedWriter|PrintWriter|Scanner|Socket|ServerSocket)\s*\(").unwrap()
});
static VAR_DECL_CONST_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(?:(?:private|protected|public|static)\s+)*(int|long|double|float|boolean|char|byte|short|String)\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*=\s*(.+);").unwrap()
});
static STREAM_SORT_FILTER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*sorted\s*\([^)]*\)\s*\.\s*filter\s*\(").unwrap());
static OPTIONAL_OR_ELSE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\.\s*orElse\s*\(\s*(?:new\s+[A-Z]|[a-zA-Z_][a-zA-Z0-9_.]*\s*\()").unwrap()
});
static RUNTIME_CATCH_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bcatch\s*\(\s*(?:[a-zA-Z0-9_.]*\.)?(RuntimeException|NullPointerException|IndexOutOfBoundsException|ArrayIndexOutOfBoundsException|StringIndexOutOfBoundsException|ArithmeticException|ClassCastException)\b").unwrap()
});
static SELECT_COLS_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^\s*select\s+([^*\s][^;]*?)\s+from\s+").unwrap());
static RS_GET_COL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\.\s*get[A-Z][a-zA-Z0-9_]*\s*\(\s*"([^"]+)"\s*\)"#).unwrap());
static OBJECT_MAPPER_NEW_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bnew\s+ObjectMapper\s*\(").unwrap());
static LOG_CALL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:log|logger|LOGGER|LOG)\s*\.\s*(trace|debug|info|warn|error)\s*\((.+)\)")
        .unwrap()
});
static HTTP_LOOP_CALL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(restTemplate|webClient|httpClient|okHttpClient|client)\s*\.\s*(getForObject|getForEntity|postForObject|postForEntity|exchange|execute|send|sendAsync|newCall|get|post|put|delete)\s*\(").unwrap()
});
static FETCH_EAGER_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"@(OneToMany|ManyToMany)\b[^;]*FetchType\.EAGER").unwrap());
static COOKIE_NEW_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b([a-zA-Z_][a-zA-Z0-9_]*)\s*=\s*new\s+Cookie\s*\(").unwrap());
static JPA_REL_ANNO_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"@(ManyToOne|OneToMany|ManyToMany|OneToOne)\b").unwrap());
static SPRING_REPO_IFACE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"interface\s+[A-Z][a-zA-Z0-9_]*\s+extends\s+(?:JpaRepository|CrudRepository|PagingAndSortingRepository|Repository)\s*<\s*([A-Z][a-zA-Z0-9_]*)").unwrap()
});
static REPO_LIST_METHOD_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(List|Collection|Iterable|Set|Page)\s*<\s*[A-Z][a-zA-Z0-9_]*\s*>\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*\(").unwrap()
});

// Android patterns
static SENSOR_REG_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*registerListener\s*\(([^)]+)\)").unwrap());
static ALARM_REPEAT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*setRepeating\s*\(").unwrap());
static ALARM_EXACT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*(setExact|setExactAndAllowWhileIdle)\s*\(").unwrap());
static OPEN_CONN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*openConnection\s*\(").unwrap());
static MULTICAST_LOCK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bcreateMulticastLock\b").unwrap());
static KEEP_SCREEN_ADD_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*addFlags\s*\([^)]*FLAG_KEEP_SCREEN_ON").unwrap());
static KEEP_SCREEN_SET_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*setFlags\s*\([^)]*FLAG_KEEP_SCREEN_ON").unwrap());
static WAKE_LOCK_NEW_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*newWakeLock\s*\([^)]*PARTIAL_WAKE_LOCK").unwrap());
static WAKE_ACQUIRE_EMPTY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*acquire\s*\(\s*\)").unwrap());
static RENDER_CONT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*setRenderMode\s*\([^)]*RENDERMODE_CONTINUOUSLY").unwrap());
static VOICE_SESSION_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bnew\s+VoiceInteractionSession\s*\(").unwrap());
static VOICE_KEEP_AWAKE_TRUE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*setKeepAwake\s*\(\s*true\s*\)").unwrap());
static CAMERA_OPEN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bCamera\s*\.\s*open\s*\(").unwrap());
static REQ_LOC_UPDATES_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*requestLocationUpdates\s*\(([^)]+)\)").unwrap());
static MEDIA_RECORDER_NEW_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bnew\s+MediaRecorder\s*\(").unwrap());
static MEDIA_PLAYER_NEW_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bnew\s+MediaPlayer\s*\(").unwrap());
static ROTATION_VECTOR_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bSensor\s*\.\s*TYPE_ROTATION_VECTOR\b").unwrap());
static BRIGHTNESS_FULL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\.\s*screenBrightness\s*=\s*(?:[^;]*BRIGHTNESS_OVERRIDE_FULL|1(?:\.0+)?f?)\b")
        .unwrap()
});
static BLE_ADV_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\.\s*setAdvertiseMode\s*\([^)]*(ADVERTISE_MODE_LOW_LATENCY|ADVERTISE_MODE_BALANCED)",
    )
    .unwrap()
});
static BLE_PRIO_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\.\s*requestConnectionPriority\s*\([^)]*(CONNECTION_PRIORITY_HIGH|CONNECTION_PRIORITY_BALANCED)").unwrap()
});
static VIBRATE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(VIBRATOR_SERVICE|VIBRATOR_MANAGER_SERVICE)\b|\.\s*vibrate\s*\(").unwrap()
});
static NOTIF_SOUND_VIB_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*(setSound|setVibrate|setVibrationPattern)\s*\(").unwrap());
static TORCH_ON_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*setTorchMode\s*\([^,]+,\s*true\s*\)").unwrap());
static FRAME_RATE_HIGH_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.\s*setFrameRate\s*\(\s*(90|120|144)(?:\.0+)?f?\b").unwrap());

pub fn analyze(ctx: &mut AnalysisContext<'_>) {
    let lex = CLexed::parse(ctx.source, false, true);
    let full_code = &lex.code_only;

    // GCI2: Multiple if-else chains
    if ctx.has_rule("GCI2") {
        for (line, col, var, count) in detect_multiple_if_else_chains(&lex.code_lines, "else if") {
            ctx.report(
                "GCI2",
                line,
                col,
                col + 2,
                format!("Variable `{var}` is tested across {count} if/else-if/else branches; prefer switch or refactoring"),
            );
        }
    }

    // GCI5, GCI32, GCI76, GCI77, GCI79, GCI82, GCI94, GCI98, GCI604, GCI605, GCI606, S6904, CRJVM*
    let has_append_in_loop = lex
        .code_lines
        .iter()
        .enumerate()
        .any(|(i, l)| lex.in_loop(i + 1) && l.contains(".append("));
    let has_add_batch = full_code.contains(".addBatch(");
    let has_file_exists_guard =
        full_code.contains(".exists()") || full_code.contains("Files.exists");
    let has_release_call = full_code.contains(".release()");
    let has_remove_updates = full_code.contains(".removeUpdates(");
    let has_unregister_listener = full_code.contains(".unregisterListener(");
    let has_gzip_stream = full_code.contains("GZIPOutputStream");
    let has_ble_import = ctx.source.contains("android.bluetooth.le");
    let has_fused_loc = ctx.source.contains("com.google.android.gms.location");
    let has_try_finally_close = full_code.contains("finally") && full_code.contains(".close()");
    let has_set_keep_awake_false = full_code.contains("setKeepAwake(false)");

    // Track ResultSet getters for GCI95
    let rs_used_cols: HashSet<String> = RS_GET_COL_RE
        .captures_iter(ctx.source)
        .filter_map(|c| c.get(1).map(|m| m.as_str().to_ascii_lowercase()))
        .collect();
    let uses_result_set = full_code.contains("ResultSet") && !rs_used_cols.is_empty();

    // Pre-scan for CRJVM206: check if file contains Spring Data repository + JPA relations
    let has_jpa_relation = JPA_REL_ANNO_RE.is_match(full_code);
    let has_spring_repo = SPRING_REPO_IFACE_RE.is_match(full_code);

    // Line-by-line analysis on lexed code
    for (idx, code_line) in lex.code_lines.iter().enumerate() {
        let line_num = idx + 1;
        let orig_line = ctx.lines.get(idx).copied().unwrap_or("");
        let in_loop = lex.in_loop(line_num);

        // GCI1: Spring repository call inside loop or stream
        if in_loop {
            if let Some(cap) = REPO_CALL_RE.captures(code_line) {
                let method = cap.get(2).unwrap().as_str();
                if !matches!(
                    method,
                    "findAllById" | "saveAll" | "deleteAll" | "deleteAllById"
                ) {
                    let m = cap.get(0).unwrap();
                    ctx.report(
                        "GCI1",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        format!("Spring repository call `.{method}()` inside loop/stream; batch with findAllById or a bulk query"),
                    );
                }
            }
        }

        // GCI3 & GCI69: Collection size / function call in loop condition
        if let Some(cond_cap) = FOR_COND_RE
            .captures(code_line)
            .or_else(|| WHILE_COND_RE.captures(code_line))
        {
            let cond = cond_cap.get(1).unwrap();
            let cond_str = cond.as_str();
            if let Some(sm) = SIZE_CALL_RE.find(cond_str) {
                let col = cond.start() + sm.start() + 1;
                ctx.report(
                    "GCI3",
                    line_num,
                    col,
                    col + sm.len(),
                    "Collection/array size evaluated in loop condition on every iteration",
                );
            } else if let Some(fm) = ANY_CALL_RE.captures(cond_str) {
                let fn_name = fm.get(1).unwrap().as_str();
                if !matches!(
                    fn_name,
                    "hasNext" | "next" | "hasMoreElements" | "nextElement" | "size" | "length"
                ) {
                    let m = fm.get(0).unwrap();
                    let col = cond.start() + m.start() + 1;
                    ctx.report(
                        "GCI69",
                        line_num,
                        col,
                        col + m.len(),
                        format!(
                            "Function `{fn_name}()` invoked in loop condition on every iteration"
                        ),
                    );
                }
            }
        }

        // GCI5: Statement instead of PreparedStatement
        if let Some(m) = CREATE_STMT_RE.find(code_line) {
            ctx.report(
                "GCI5",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Using `createStatement()` instead of precompiled `prepareStatement()`",
            );
        }

        // GCI27: Manual array copy loop
        if in_loop {
            if let Some(cap) = ARRAY_COPY_ASSIGN_RE.captures(code_line) {
                let dst = cap.get(1).unwrap().as_str();
                let idx1 = cap.get(2).unwrap().as_str();
                let src = cap.get(3).unwrap().as_str();
                let idx2 = cap.get(4).unwrap().as_str();
                if dst != src && idx1 == idx2 {
                    let m = cap.get(0).unwrap();
                    ctx.report(
                        "GCI27",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "Manual element-by-element array copy in loop; use System.arraycopy() or Arrays.copyOf()",
                    );
                }
            }
        }

        // GCI28: Catching FileNotFoundException without prior existence check
        if (code_line.contains("FileNotFoundException")
            || code_line.contains("NoSuchFileException"))
            && code_line.contains("catch")
            && !has_file_exists_guard
        {
            let (col, end_col) = find_substring_col(code_line, "catch");
            ctx.report(
                "GCI28",
                line_num,
                col,
                end_col,
                "Handling FileNotFoundException via catch instead of checking file existence upfront",
            );
        }

        // GCI32: StringBuilder()/StringBuffer() without initial capacity when used in loops
        if has_append_in_loop {
            if let Some(m) = SB_EMPTY_RE.find(code_line) {
                ctx.report(
                    "GCI32",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "StringBuilder/StringBuffer initialized without capacity before loop appends",
                );
            }
        }

        // GCI72: SQL query inside loop
        if in_loop {
            if let Some(m) = SQL_EXEC_RE.find(code_line) {
                ctx.report(
                    "GCI72",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "SQL query executed inside a loop; consolidate into a batch/bulk query",
                );
            }
        }

        // GCI76: Static mutable collections
        if let Some(m) = STATIC_COLLECTION_RE.find(code_line) {
            ctx.report(
                "GCI76",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Static mutable collection field can hinder GC and cause memory retention; prefer singleton or immutable List.of/Map.of",
            );
        }

        // GCI77: Pattern.compile() in non-static context
        if let Some(m) = PATTERN_COMPILE_RE.find(code_line) {
            if !code_line.contains("static") {
                ctx.report(
                    "GCI77",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "Pattern.compile() called in non-static context; hoist to a `static final Pattern` field",
                );
            }
        }

        // GCI78: Constant parameter inside batch update loop
        if in_loop && has_add_batch {
            if let Some(cap) = BATCH_SET_RE.captures(orig_line) {
                let arg = cap.get(2).unwrap().as_str().trim();
                let is_const_lit = arg.starts_with('"')
                    || arg == "true"
                    || arg == "false"
                    || arg
                        .chars()
                        .all(|c| c.is_ascii_digit() || c == '.' || c == '-');
                if is_const_lit {
                    let m = cap.get(0).unwrap();
                    ctx.report(
                        "GCI78",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        format!("Constant parameter `{arg}` set repeatedly inside batch loop; inline into the SQL query string"),
                    );
                }
            }
        }

        // GCI79: AutoCloseable resource not inside try-with-resources
        if let Some(m) = AUTOCLOSEABLE_NEW_RE.find(code_line) {
            let trimmed = code_line.trim();
            let in_try_header = trimmed.starts_with("try")
                || (idx > 0 && lex.code_lines[idx - 1].trim().ends_with("try ("));
            if !in_try_header && !has_try_finally_close {
                ctx.report(
                    "GCI79",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "AutoCloseable I/O resource allocated outside try-with-resources (`try (...)`)",
                );
            }
        }

        // GCI82: Local/static primitive or String variable never reassigned -> final
        if let Some(cap) = VAR_DECL_CONST_RE.captures(code_line) {
            if !code_line.contains("final ")
                && !code_line.trim_start().starts_with("for")
                && !code_line.trim_start().starts_with("return")
            {
                let var_name = cap.get(2).unwrap().as_str();
                let rhs = orig_line.split('=').nth(1).unwrap_or("").trim();
                let is_const_init = rhs.starts_with('"')
                    || rhs.starts_with('\'')
                    || rhs.starts_with("true")
                    || rhs.starts_with("false")
                    || rhs
                        .chars()
                        .next()
                        .map(|c| c.is_ascii_digit())
                        .unwrap_or(false);
                if (is_const_init || code_line.contains("static "))
                    && !lex.is_var_reassigned_in_same_scope(line_num, var_name)
                {
                    let (col, end_col) = find_substring_col(code_line, var_name);
                    ctx.report(
                        "GCI82",
                        line_num,
                        col,
                        end_col,
                        format!(
                            "Variable `{var_name}` is never reassigned and can be declared `final`"
                        ),
                    );
                }
            }
        }

        // GCI91: Stream sorted().filter()
        if let Some(m) = STREAM_SORT_FILTER_RE.find(code_line) {
            ctx.report(
                "GCI91",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Stream calls `.sorted()` before `.filter()`; filter elements first to reduce sort work",
            );
        }

        // GCI94: Optional.orElse(call())
        if let Some(m) = OPTIONAL_OR_ELSE_RE.find(code_line) {
            ctx.report(
                "GCI94",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Optional.orElse(...) eagerly evaluates fallback call; use lazy .orElseGet(() -> ...)",
            );
        }

        // GCI98: Catching RuntimeException / NPE / IndexOutOfBounds
        if let Some(cap) = RUNTIME_CATCH_RE.captures(code_line) {
            let ex = cap.get(1).unwrap().as_str();
            let m = cap.get(0).unwrap();
            ctx.report(
                "GCI98",
                line_num,
                m.start() + 1,
                m.end() + 1,
                format!("Catching `{ex}` instead of using a lightweight precondition check"),
            );
        }

        // GCI604 (PR #453): new ObjectMapper() in non-static context
        if let Some(m) = OBJECT_MAPPER_NEW_RE.find(code_line) {
            if !code_line.contains("static") {
                ctx.report(
                    "GCI604",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "Repeated `new ObjectMapper()` creation; reuse a `static final` or injected ObjectMapper",
                );
            }
        }

        // GCI605 (PR #454): Eager log construction
        if let Some(cap) = LOG_CALL_RE.captures(orig_line) {
            let args = cap.get(2).unwrap().as_str();
            if args.contains("String.format(") || (args.contains(" + ") && args.contains('"')) {
                let m = cap.get(0).unwrap();
                ctx.report(
                    "GCI605",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "Eager log message formatting (`String.format` or `+` concatenation); use `{}` placeholders",
                );
            }
        }

        // GCI606 (PR #455): HTTP call inside loop
        if in_loop {
            if let Some(cap) = HTTP_LOOP_CALL_RE.captures(code_line) {
                let m = cap.get(0).unwrap();
                ctx.report(
                    "GCI606",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "HTTP client request executed inside loop; use batch endpoints or caching",
                );
            }
        }

        // S6904: FetchType.EAGER on @OneToMany / @ManyToMany
        if let Some(m) = FETCH_EAGER_RE.find(code_line) {
            ctx.report(
                "S6904",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "JPA collection association uses FetchType.EAGER; prefer FetchType.LAZY",
            );
        }

        // CRJVM207 (PR #170): new Cookie(...) without setMaxAge
        if let Some(cap) = COOKIE_NEW_RE.captures(code_line) {
            let var = cap.get(1).unwrap().as_str();
            let set_age_pat = format!("{var}.setMaxAge(");
            if !full_code.contains(&set_age_pat) {
                let m = cap.get(0).unwrap();
                ctx.report(
                    "CRJVM207",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    format!("Cookie `{var}` created without expiration via `.setMaxAge(...)`"),
                );
            }
        }

        // CRJVM-INDEX (PR #143 / EC66): JPA relationship without @Index
        if let Some(m) = JPA_REL_ANNO_RE.find(code_line) {
            let window_end = (idx + 6).min(lex.code_lines.len());
            let window = lex.code_lines[idx.saturating_sub(1)..window_end].join("\n");
            if !window.contains("@Index") && !window.contains("indexes") && !window.contains("@Id")
            {
                ctx.report(
                    "CRJVM-INDEX",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "JPA association missing `@Index` / `@JoinTable(indexes = ...)` on foreign key column",
                );
            }
        }

        // CRJVM206 (PR #147 / PR #412): Spring repository method returning collection on entity with @OneToMany/@ManyToMany without JOIN FETCH or @EntityGraph
        if has_spring_repo && has_jpa_relation {
            if let Some(cap) = REPO_LIST_METHOD_RE.captures(code_line) {
                let method = cap.get(2).unwrap().as_str();
                let prev_ctx = lex.code_lines[idx.saturating_sub(3)..=idx].join("\n");
                let prev_orig = ctx.lines[idx.saturating_sub(3)..=idx].join("\n");
                if !prev_ctx.contains("@EntityGraph")
                    && !prev_orig.to_ascii_uppercase().contains("JOIN FETCH")
                {
                    let m = cap.get(0).unwrap();
                    ctx.report(
                        "CRJVM206",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        format!("Repository method `{method}()` returns a collection without `@EntityGraph` or `JOIN FETCH` (N+1 risk)"),
                    );
                }
            }
        }

        // ---- ANDROID JAVA RULES (GCI500 - GCI532) ----
        if let Some(cap) = SENSOR_REG_RE.captures(code_line) {
            let arg_count = cap.get(1).unwrap().as_str().split(',').count();
            let m = cap.get(0).unwrap();
            if arg_count == 3 {
                ctx.report(
                    "GCI500",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "SensorManager.registerListener() missing 4th `maxReportLatencyUs` argument for hardware FIFO batching",
                );
            }
            if !has_unregister_listener {
                ctx.report(
                    "GCI514",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "SensorManager.registerListener() called without matching unregisterListener() in file",
                );
            }
        }
        if let Some(m) = ALARM_REPEAT_RE.find(code_line) {
            ctx.report(
                "GCI501",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "AlarmManager.setRepeating() prevents radio batching; prefer JobScheduler / WorkManager",
            );
            ctx.report(
                "GCI509",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Use AlarmManager.setInexactRepeating() instead of rigid setRepeating()",
            );
        }
        if let Some(m) = ALARM_EXACT_RE.find(code_line) {
            ctx.report(
                "GCI509",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Rigid exact alarm prevents OS Doze coalescing; prefer inexact alarms",
            );
        }
        if in_loop {
            if let Some(m) = OPEN_CONN_RE.find(code_line) {
                ctx.report(
                    "GCI502",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "Calling URL.openConnection() inside a loop drains battery via repeated radio wake-ups",
                );
            }
        }
        if let Some(m) = MULTICAST_LOCK_RE.find(code_line) {
            if !has_release_call {
                ctx.report(
                    "GCI503",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "WifiManager.MulticastLock created without matching `.release()` call",
                );
            }
        }
        if code_line.contains(".getOutputStream()")
            && (full_code.contains("HttpURLConnection") || full_code.contains("HttpsURLConnection"))
            && !has_gzip_stream
        {
            let (col, end_col) = find_substring_col(code_line, "getOutputStream");
            ctx.report(
                "GCI504",
                line_num,
                col,
                end_col,
                "HTTP output stream transmitted without GZIPOutputStream compression",
            );
        }
        if let Some(m) = KEEP_SCREEN_ADD_RE.find(code_line) {
            ctx.report(
                "GCI505",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "FLAG_KEEP_SCREEN_ON added via addFlags(); avoid preventing screen sleep",
            );
        }
        if let Some(m) = KEEP_SCREEN_SET_RE.find(code_line) {
            ctx.report(
                "GCI506",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "FLAG_KEEP_SCREEN_ON set via setFlags(); avoid preventing screen sleep",
            );
        }
        if let Some(m) = WAKE_LOCK_NEW_RE.find(code_line) {
            ctx.report(
                "GCI507",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "PARTIAL_WAKE_LOCK keeps CPU awake during idle; use WorkManager if possible",
            );
        }
        if let Some(m) = WAKE_ACQUIRE_EMPTY_RE.find(code_line) {
            if full_code.contains("WakeLock") || full_code.contains("newWakeLock") {
                ctx.report(
                    "GCI508",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "WakeLock.acquire() called without a safety timeout argument",
                );
            }
        }
        if let Some(m) = RENDER_CONT_RE.find(code_line) {
            ctx.report(
                "GCI510",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "GLSurfaceView uses RENDERMODE_CONTINUOUSLY; use RENDERMODE_WHEN_DIRTY",
            );
        }
        if let Some(m) = VOICE_SESSION_RE.find(code_line) {
            if !has_set_keep_awake_false {
                ctx.report(
                    "GCI511",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "VoiceInteractionSession created without calling setKeepAwake(false)",
                );
            }
        } else if let Some(m) = VOICE_KEEP_AWAKE_TRUE_RE.find(code_line) {
            ctx.report(
                "GCI511",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "VoiceInteractionSession.setKeepAwake(true) keeps CPU awake unnecessarily",
            );
        }
        if let Some(m) = CAMERA_OPEN_RE.find(code_line) {
            if !has_release_call {
                ctx.report(
                    "GCI512",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "Camera.open() without matching camera.release() in file",
                );
            }
        }
        if let Some(cap) = REQ_LOC_UPDATES_RE.captures(code_line) {
            let args: Vec<&str> = cap.get(1).unwrap().as_str().split(',').collect();
            let m = cap.get(0).unwrap();
            if !has_remove_updates {
                ctx.report(
                    "GCI513",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "LocationManager.requestLocationUpdates() without matching removeUpdates()",
                );
            }
            if args
                .first()
                .map(|a| a.contains("GPS_PROVIDER"))
                .unwrap_or(false)
                && !full_code.contains("POWER_LOW")
            {
                ctx.report(
                    "GCI524",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "Hardcoded GPS_PROVIDER instead of getBestProvider() with Criteria.POWER_LOW",
                );
            }
            if args.len() >= 3 {
                let min_time = args[1].trim();
                let min_dist = args[2].trim();
                if matches!(min_time, "0" | "0L" | "0l") {
                    ctx.report(
                        "GCI523",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "requestLocationUpdates() uses minTime=0; set a positive interval",
                    );
                }
                if matches!(min_dist, "0" | "0.0" | "0.0f" | "0f") {
                    ctx.report(
                        "GCI527",
                        line_num,
                        m.start() + 1,
                        m.end() + 1,
                        "requestLocationUpdates() uses minDistance=0; set a positive meter threshold",
                    );
                }
            }
        }
        if let Some(m) = MEDIA_RECORDER_NEW_RE.find(code_line) {
            if !has_release_call {
                ctx.report(
                    "GCI515",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "MediaRecorder instantiated without matching .release() call",
                );
            }
        }
        if let Some(m) = MEDIA_PLAYER_NEW_RE.find(code_line) {
            if !has_release_call {
                ctx.report(
                    "GCI516",
                    line_num,
                    m.start() + 1,
                    m.end() + 1,
                    "MediaPlayer instantiated without matching .release() call",
                );
            }
        }
        if code_line.trim_start().starts_with("import ") {
            if code_line.contains("android.location.") && !has_fused_loc {
                let (col, end_col) = find_substring_col(code_line, "android.location");
                ctx.report(
                    "GCI517",
                    line_num,
                    col,
                    end_col,
                    "Raw `android.location` API used; prefer Google Play Services FusedLocationProviderClient",
                );
            }
            if code_line.contains("android.bluetooth.")
                && !code_line.contains("android.bluetooth.le")
                && !has_ble_import
            {
                let (col, end_col) = find_substring_col(code_line, "android.bluetooth");
                ctx.report(
                    "GCI518",
                    line_num,
                    col,
                    end_col,
                    "Classic `android.bluetooth` used without `android.bluetooth.le` BLE APIs",
                );
            }
            if code_line.contains("com.google.android.gms.analytics.Tracker")
                || code_line.contains("com.google.firebase.analytics")
            {
                let (col, end_col) = find_substring_col(code_line, "analytics");
                ctx.report(
                    "GCI532",
                    line_num,
                    col,
                    end_col,
                    "Google/Firebase Analytics tracker import increases telemetry network & energy usage",
                );
            }
        }
        if let Some(m) = ROTATION_VECTOR_RE.find(code_line) {
            ctx.report(
                "GCI521",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Sensor.TYPE_ROTATION_VECTOR powers gyroscope; prefer TYPE_GEOMAGNETIC_ROTATION_VECTOR",
            );
        }
        if let Some(m) = BRIGHTNESS_FULL_RE.find(code_line) {
            ctx.report(
                "GCI522",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Overriding screenBrightness disables adaptive brightness and drains battery",
            );
        }
        if let Some(m) = BLE_ADV_RE.find(code_line) {
            ctx.report(
                "GCI525",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "BLE advertise mode not set to ADVERTISE_MODE_LOW_POWER",
            );
        }
        if let Some(m) = BLE_PRIO_RE.find(code_line) {
            ctx.report(
                "GCI526",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "BLE connection priority should prefer CONNECTION_PRIORITY_LOW_POWER",
            );
        }
        if let Some(m) = VIBRATE_RE.find(code_line) {
            ctx.report(
                "GCI528",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Device vibrator invocation consumes extra hardware motor power",
            );
        }
        if let Some(m) = NOTIF_SOUND_VIB_RE.find(code_line) {
            ctx.report(
                "GCI529",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Notification explicitly sets sound or vibration instead of thrifty defaults",
            );
        }
        if let Some(m) = TORCH_ON_RE.find(code_line) {
            ctx.report(
                "GCI530",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Enabling camera torch programmatically drains battery rapidly",
            );
        }
        if let Some(m) = FRAME_RATE_HIGH_RE.find(code_line) {
            ctx.report(
                "GCI531",
                line_num,
                m.start() + 1,
                m.end() + 1,
                "Surface.setFrameRate > 60Hz increases display/GPU energy usage",
            );
        }
    }

    // String-literal checks (SQL, Image formats, Inline SVG)
    for lit in &lex.strings {
        if is_select_star_sql(&lit.text) {
            ctx.report(
                "GCI74",
                lit.line,
                lit.col,
                lit.end_col,
                "Avoid `SELECT * FROM` queries; explicitly specify required columns",
            );
        } else if is_unbounded_select_sql(&lit.text) {
            ctx.report(
                "GCI24",
                lit.line,
                lit.col,
                lit.end_col,
                "SQL SELECT query appears unbounded; add LIMIT, FETCH FIRST, or pagination",
            );
        }

        if uses_result_set {
            if let Some(cap) = SELECT_COLS_RE.captures(&lit.text) {
                let cols_part = cap.get(1).unwrap().as_str();
                for raw_col in cols_part.split(',') {
                    let col_name = raw_col
                        .split_whitespace()
                        .next_back()
                        .unwrap_or("")
                        .split('.')
                        .next_back()
                        .unwrap_or("")
                        .trim_matches(|c| c == '`' || c == '"')
                        .to_ascii_lowercase();
                    if !col_name.is_empty()
                        && col_name
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_')
                        && !rs_used_cols.contains(&col_name)
                    {
                        ctx.report(
                            "GCI95",
                            lit.line,
                            lit.col,
                            lit.end_col,
                            format!("SQL column `{col_name}` is queried in SELECT but never read from ResultSet"),
                        );
                        break;
                    }
                }
            }
        }

        if let Some(reason) = check_unoptimized_svg(&lit.text) {
            ctx.report("GCI10-JAVA", lit.line, lit.col, lit.end_col, reason);
        }
        if let Some(img) = contains_heavy_image_ext(&lit.text) {
            ctx.report(
                "GCI203",
                lit.line,
                lit.col,
                lit.end_col,
                format!("Unoptimized image format `{img}`; prefer lightweight .svg or .webp"),
            );
        }
        if lit.text.to_ascii_lowercase().ends_with(".csv") {
            ctx.report(
                "GCI99",
                lit.line,
                lit.col,
                lit.end_col,
                "CSV data file referenced; prefer compressed columnar formats like Parquet for large datasets",
            );
        }
    }

    analyze_common_c_style_extensions(ctx, &lex);
}
