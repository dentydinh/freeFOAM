import argparse
import pathlib
import re
import struct
import sys
import tomllib
import zlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
SRC = ROOT / "src"
ENGINE_DIR = SRC / "engine"
UI_DIR = SRC / "studio" / "client" / "ui"
ASSETS_DIR = ROOT / "assets"
SCREENS = ROOT / "docs" / "screens"

DIALOG_FORM_FILES = {
    "dialogs/bcPopup.rs",
    "dialogs/materialPopup.rs",
    "dialogs/meshPopup.rs",
    "dialogs/settings.rs",
    "panels/inspector.rs",
    "dialogs/newCaseWizard.rs",
    "dialogs/importDialog.rs",
    "dialogs/graphicsPopup.rs",
    "dialogs/remoteSyncDialog.rs",
    "dialogs/screenCapture.rs",
    "panels/schemaForm.rs",
    "panels/caseBrowser.rs",
    "chrome/toolPalette.rs",
    "panels/cadToolHud.rs",
    "dialogs/dialogShell.rs",
}

DIALOG_SHELL_ONLY_FILES = {
    "dialogs/bcPopup.rs",
    "dialogs/materialPopup.rs",
    "dialogs/meshPopup.rs",
    "dialogs/settings.rs",
    "panels/inspector.rs",
    "dialogs/newCaseWizard.rs",
    "dialogs/importDialog.rs",
    "dialogs/graphicsPopup.rs",
    "dialogs/remoteSyncDialog.rs",
    "dialogs/screenCapture.rs",
    "chrome/toolPalette.rs",
}

EXEMPT_TRAIT_FNS = {
    "from_str", "partial_cmp", "try_from", "as_ref", "as_mut", "deref_mut",
    "clear_color", "on_exit", "raw_input_hook", "persist_egui_memory",
    "finish_prepare", "poll_next", "size_hint", "into_iter", "from_iter",
    "source_pos", "eq_ignore_ascii_case", "visit_str", "visit_string",
    "visit_map", "visit_seq", "visit_u64", "visit_i64", "visit_f64",
    "serialize_bool", "serialize_i8", "serialize_i16", "serialize_i32",
    "serialize_i64", "serialize_i128", "serialize_u8", "serialize_u16",
    "serialize_u32", "serialize_u64", "serialize_u128", "serialize_f32",
    "serialize_f64", "serialize_char", "serialize_str", "serialize_bytes",
    "serialize_none", "serialize_some", "serialize_unit", "serialize_unit_struct",
    "serialize_unit_variant", "serialize_newtype_struct", "serialize_newtype_variant",
    "serialize_seq", "serialize_tuple", "serialize_tuple_struct", "serialize_tuple_variant",
    "serialize_map", "serialize_struct", "serialize_struct_variant",
    "serialize_element", "serialize_field", "serialize_key", "serialize_value",
    "deserialize_any", "deserialize_option", "deserialize_newtype_struct",
    "deserialize_enum", "next_element_seed", "next_key_seed", "next_value_seed",
    "variant_seed", "unit_variant", "newtype_variant_seed", "tuple_variant",
    "struct_variant",
}


def strip_quoted_literals(line: str, is_rust: bool) -> str:
    if is_rust:
        line = re.sub(r'r#".*?"#', '""', line)
        line = re.sub(r'r".*?"', '""', line)
    out: list[str] = []
    i = 0
    n = len(line)
    in_str = False
    in_chr = False
    while i < n:
        ch = line[i]
        if in_str:
            if ch == "\\" and i + 1 < n:
                i += 2
                continue
            if ch == '"':
                in_str = False
        elif in_chr:
            if ch == "\\" and i + 1 < n:
                i += 2
                continue
            if ch == "'":
                in_chr = False
        else:
            if ch == '"':
                in_str = True
            elif ch == "'" and i + 2 < n and (line[i + 2] == "'" or line[i + 1] == "\\"):
                in_chr = True
            else:
                out.append(ch)
        i += 1
    return "".join(out)


def run_static_gate() -> list[str]:
    failures: list[str] = []

    hover_hits: list[str] = []
    cfg_test_hits: list[str] = []
    serde_alias_hits: list[str] = []
    raw_ctrl_hits: list[str] = []
    raw_interact_hits: list[str] = []
    hard_font_hits: list[str] = []
    hard_color_hits: list[str] = []
    area_dialog_hits: list[str] = []
    snake_ident_hits: list[str] = []
    cad_dead_code_hits: list[str] = []
    fake_geom_preview_hits: list[str] = []
    serde_json_hits: list[str] = []
    engine_json_hits: list[str] = []
    asset_json_hits: list[str] = []
    raw_delete_engine_hits: list[str] = []
    custom_loop_grouper_hits: list[str] = []
    mojibake_hits: list[str] = []
    bc_guess_hits: list[str] = []
    dialog_guide_missing: list[str] = []
    resize_grip_hits: list[str] = []
    code_comment_hits: list[str] = []
    office_hardcode_hits: list[str] = []
    cached_galley_hits: list[str] = []
    client_raw_rgb_hits: list[str] = []

    for rs in sorted(SRC.rglob("*.rs")):
        rel_src = rs.relative_to(SRC).as_posix()
        txt = rs.read_text(encoding="utf-8", errors="ignore")
        for m in re.finditer(r"\.(?:on_hover_text|on_disabled_hover_text)\b", txt):
            hover_hits.append(f"{rel_src}:{txt[:m.start()].count(chr(10))+1}")
        for m in re.finditer(r"#\[cfg\(test\)\]", txt):
            cfg_test_hits.append(f"{rel_src}:{txt[:m.start()].count(chr(10))+1}")
        for m in re.finditer(r"serde\(alias|rename_all\s*=\s*\"snake_case\"", txt):
            serde_alias_hits.append(f"{rel_src}:{txt[:m.start()].count(chr(10))+1}")

        is_generated = any(l.strip() == "// @generated" for l in txt.splitlines()[:4])
        if not is_generated:
            for m in re.finditer(r"\bserde_json\b", txt):
                serde_json_hits.append(f"{rel_src}:{txt[:m.start()].count(chr(10))+1}")
            for tok in ("\u00c2\u00b7", "m\u00c2\u00b3", "m\u00c2\u00b2", "\u00e2\u2020\u2019", "\u00ce\u00b5", "\u00cf\u2030", "\u00ce\u00bc", "\u00e2\u02c6\u017e"):
                if tok in txt:
                    mojibake_hits.append(f"{rel_src}:({tok})")
            for m in re.finditer(r"\binferRoleFromName\b", txt):
                bc_guess_hits.append(f"{rel_src}:{txt[:m.start()].count(chr(10))+1} (inferRoleFromName)")
            for m in re.finditer(r"(?:resizable:\s*true|\.resizable\(\s*true\s*\))", txt):
                resize_grip_hits.append(f"{rel_src}:{txt[:m.start()].count(chr(10))+1} ({m.group(0)})")

        if rs.name != "wslConsole.rs" and not is_generated:
            if "_" in rs.stem:
                snake_ident_hits.append(f"{rel_src}:filename({rs.name})")
            for lineno, line in enumerate(txt.splitlines(), 1):
                stripped = line.strip()
                if stripped.startswith("//"):
                    continue
                m_fn = re.match(
                    r"^(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?(?:unsafe\s+)?fn\s+([a-z][a-z0-9]*_[a-z0-9_]+)\b",
                    stripped,
                )
                if m_fn and m_fn.group(1) not in EXEMPT_TRAIT_FNS:
                    snake_ident_hits.append(f"{rel_src}:{lineno} fn {m_fn.group(1)}")
                m_use = re.match(r"^use\s+.*\bas\s+([a-z][a-z0-9]*_[a-z0-9_]+)\s*;", stripped)
                if m_use:
                    snake_ident_hits.append(f"{rel_src}:{lineno} alias {m_use.group(1)}")
                m_let = re.match(
                    r"^(?:let(?:\s+mut)?|for)\s+(?:\(([^)]+)\)|([a-z][a-z0-9]*_[a-z0-9_]+))\b",
                    stripped,
                )
                if m_let:
                    if m_let.group(2):
                        snake_ident_hits.append(f"{rel_src}:{lineno} let {m_let.group(2)}")
                    elif m_let.group(1):
                        for tok in re.findall(r"\b(?:mut\s+)?([a-z][a-z0-9]*_[a-z0-9_]+)\b", m_let.group(1)):
                            if not tok.startswith("_"):
                                snake_ident_hits.append(f"{rel_src}:{lineno} let ({tok})")

        if rs.name in ("cadToolState.rs", "toolCommands.rs", "uiKit.rs", "cadToolHud.rs"):
            for m in re.finditer(r"#\[allow\([^]]*\bdead_code\b[^]]*\)\]", txt):
                cad_dead_code_hits.append(f"{rel_src}:{txt[:m.start()].count(chr(10))+1}")
        if rs.name == "cadToolHud.rs":
            for m in re.finditer(r"\b(?:drawPullGhostPreview|drawSketchSessionEntities)\b", txt):
                fake_geom_preview_hits.append(f"{rel_src}:{txt[:m.start()].count(chr(10))+1} ({m.group(0)})")

    for cpp in sorted(ENGINE_DIR.rglob("*.cpp")) + sorted(ENGINE_DIR.rglob("*.hpp")):
        if "ffmeshing" in cpp.parts or cpp.name.endswith("Generated.h"):
            continue
        txt = cpp.read_text(encoding="utf-8", errors="ignore")
        rel_cpp = cpp.relative_to(ROOT).as_posix()
        for m in re.finditer(r"\b(?:ff::jsonGet\w*|ff::jsonEscape|HttpResponse::json)\b", txt):
            engine_json_hits.append(f"{rel_cpp}:{txt[:m.start()].count(chr(10))+1} ({m.group(0)})")
        for m in re.finditer(r"\bgroupEdgesIntoClosedLoops\b", txt):
            custom_loop_grouper_hits.append(f"{rel_cpp}:{txt[:m.start()].count(chr(10))+1}")
        for lineno, line in enumerate(txt.splitlines(), 1):
            if re.search(r"(?<!=\s)\bdelete\s+(?!\s*;)", line) and "= delete" not in line:
                raw_delete_engine_hits.append(f"{rel_cpp}:{lineno}")

    if ASSETS_DIR.exists():
        for jf in sorted(ASSETS_DIR.rglob("*.json")):
            asset_json_hits.append(jf.relative_to(ROOT).as_posix())

    for rs in sorted((SRC / "studio" / "client").rglob("*.rs")):
        rel_client = rs.relative_to(SRC / "studio" / "client").as_posix()
        txt = rs.read_text(encoding="utf-8", errors="ignore")
        if rel_client not in ("ui/kit/uiKit.rs", "ui/dialogs/dialogShell.rs", "ui/kit/theme.rs", "ui/wslConsole.rs"):
            for m in re.finditer(r"ui\.menu_button\(|\.context_menu\(", txt):
                raw_ctrl_hits.append(f"{rel_client}:{txt[:m.start()].count(chr(10))+1} ({m.group(0)})")

    for rs in sorted(UI_DIR.rglob("*.rs")):
        rel_ui = rs.relative_to(UI_DIR).as_posix()
        txt = rs.read_text(encoding="utf-8", errors="ignore")

        if rel_ui not in ("kit/uiKit.rs", "dialogs/dialogShell.rs", "kit/theme.rs"):
            for m in re.finditer(
                r"egui::(?:Frame::new|Window::new|TextEdit::singleline|ComboBox|DragValue)|ui\.(?:button|checkbox)\(",
                txt,
            ):
                raw_ctrl_hits.append(f"{rel_ui}:{txt[:m.start()].count(chr(10))+1} ({m.group(0)})")

        if rel_ui not in ("kit/uiKit.rs", "dialogs/dialogShell.rs"):
            for m in re.finditer(r"global_style\(\)\.spacing\.interact_size\.y", txt):
                raw_interact_hits.append(f"{rel_ui}:{txt[:m.start()].count(chr(10))+1}")

        if rel_ui not in ("kit/uiKit.rs", "kit/fonts.rs", "panels/viewportHud.rs", "wslConsole.rs"):
            for m in re.finditer(
                r"FontId::(?:proportional|monospace)\(\s*[0-9.]+|\.(?:size)\(\s*[0-9.]+\s*\)",
                txt,
            ):
                hard_font_hits.append(f"{rel_ui}:{txt[:m.start()].count(chr(10))+1} ({m.group(0)})")

        if rel_ui in DIALOG_FORM_FILES:
            for m in re.finditer(r"Color32::from_rgb\([^)]+\)", txt):
                hard_color_hits.append(f"{rel_ui}:{txt[:m.start()].count(chr(10))+1} ({m.group(0)})")
            if rel_ui != "dialogs/dialogShell.rs":
                for m in re.finditer(r"ui\.add_enabled_ui\(\s*false|painter\(\)\.circle_filled\(", txt):
                    raw_ctrl_hits.append(f"{rel_ui}:{txt[:m.start()].count(chr(10))+1} ({m.group(0)})")

        if rel_ui in DIALOG_SHELL_ONLY_FILES:
            for m in re.finditer(r"egui::Area::new|uiKit::floatingPanel\(", txt):
                area_dialog_hits.append(f"{rel_ui}:{txt[:m.start()].count(chr(10))+1} ({m.group(0)})")
        elif rel_ui == "panels/cadToolHud.rs":
            for m in re.finditer(r"ffCadToolGuideHud|ffCadToolOptionsHud", txt):
                area_dialog_hits.append(f"{rel_ui}:{txt[:m.start()].count(chr(10))+1} ({m.group(0)})")

    guide_dir = ROOT / "assets" / "i18n" / "guide" / "en_US"
    toml_keys: set[str] = set()
    for tf in sorted(guide_dir.glob("*.toml")):
        data = tomllib.loads(tf.read_text(encoding="utf-8"))
        toml_keys.update(data.keys())

    client_txt = "\n".join(
        p.read_text(encoding="utf-8", errors="ignore")
        for p in (SRC / "studio").rglob("*.rs")
    )
    used_mesh_keys = set(re.findall(r'"((?:snappy|cfmesh|physics|solve|cad)\.[a-zA-Z0-9_.]+)"', client_txt))
    defined_mesh_keys = {k for k in toml_keys if k.startswith(("snappy.", "cfmesh.", "physics.", "solve.", "cad."))}
    missing_toml = sorted(used_mesh_keys - defined_mesh_keys)
    for m in re.finditer(r'guideKey:\s*Some\("([^"]+)"\)', client_txt):
        gk = m.group(1)
        if gk not in toml_keys:
            dialog_guide_missing.append(gk)
    unused_toml = sorted(defined_mesh_keys - used_mesh_keys)

    uikit_path = SRC / "studio" / "uikit" / "uiKit.rs"
    kit_dir = SRC / "studio" / "uikit" / "kit"
    uikit_files = [uikit_path] + (sorted(kit_dir.rglob("*.rs")) if kit_dir.exists() else [])
    uikit_resolved = {p.resolve() for p in uikit_files}
    other_client_txt = "\n".join(
        p.read_text(encoding="utf-8", errors="ignore")
        for p in (SRC / "studio").rglob("*.rs")
        if p.resolve() not in uikit_resolved
    )
    uikit_dead_pub_fns: list[str] = []
    for uf in uikit_files:
        utxt = uf.read_text(encoding="utf-8", errors="ignore")
        rel_u = uf.relative_to(SRC / "studio" / "uikit").as_posix()
        for m in re.finditer(r"^\s*pub\s+fn\s+([A-Za-z0-9_]+)\b", utxt, re.M):
            fn_name = m.group(1)
            if not re.search(rf"\b{re.escape(fn_name)}\b", other_client_txt):
                ln = utxt[:m.start()].count("\n") + 1
                uikit_dead_pub_fns.append(f"{rel_u}:{ln} ({fn_name})")

    code_exts = {".rs", ".cpp", ".hpp", ".h", ".wgsl"}
    for p in sorted(SRC.rglob("*")):
        if not p.is_file() or p.suffix not in code_exts:
            continue
        if "ffmeshing" in p.parts or p.name in ("wslConsole.rs", "vector_math.rs"):
            continue
        if p.name.endswith("Generated.h") or p.name.endswith("Generated.rs"):
            continue
        txt = p.read_text(encoding="utf-8", errors="ignore")
        if any(l.strip() == "// @generated" for l in txt.splitlines()[:4]):
            continue
        rel_p = p.relative_to(ROOT).as_posix()
        is_rust = p.suffix == ".rs"
        for lineno, line in enumerate(txt.splitlines(), 1):
            cleaned = strip_quoted_literals(line, is_rust)
            if "//" in cleaned or "/*" in cleaned or "*/" in cleaned:
                code_comment_hits.append(f"{rel_p}:{lineno}")

    leak_patterns = (
        ("win_drive_path", re.compile(r"(?<![A-Za-z0-9_])[D-Z]:\\")),
        ("win_user_path", re.compile(r"C:\\Users\\[A-Za-z0-9._-]+", re.I)),
        ("unc_share", re.compile(r"\\\\[A-Za-z0-9_.-]+\\[A-Za-z0-9_.$-]+")),
        ("private_10_ip", re.compile(r"\b10\.\d+\.\d+\.\d+\b")),
        ("wsl_mount_path", re.compile(r"/mnt/[c-z]/", re.I)),
        ("private_key", re.compile(r"BEGIN (?:RSA |OPENSSH |EC )?PRIVATE KEY")),
    )
    for base in (SRC, ROOT / "scripts"):
        if not base.exists():
            continue
        for p in sorted(base.rglob("*")):
            if not p.is_file() or p.name == "audit_ui_gate.py" or "__pycache__" in p.parts:
                continue
            if "ffmeshing" in p.parts or p.name.endswith("Generated.h") or p.name.endswith("Generated.rs"):
                continue
            try:
                txt = p.read_text(encoding="utf-8", errors="ignore")
            except OSError:
                continue
            rel_p = p.relative_to(ROOT).as_posix()
            for lineno, line in enumerate(txt.splitlines(), 1):
                if p.name == "fonts.rs" and "C:\\Windows\\Fonts" in line:
                    continue
                if p.name == "settings.rs" and "192.168.1.50" in line:
                    continue
                for label, rx in leak_patterns:
                    if rx.search(line):
                        office_hardcode_hits.append(f"{rel_p}:{lineno} ({label})")

    for rs in sorted((SRC / "studio").rglob("*.rs")):
        txt = rs.read_text(encoding="utf-8", errors="ignore")
        rel_p = rs.relative_to(ROOT).as_posix()
        for m in re.finditer(r"Arc<\s*(?:egui::|epaint::)?Galley\s*>", txt):
            ln = txt[:m.start()].count("\n") + 1
            cached_galley_hits.append(f"{rel_p}:{ln}")

    for rs in sorted((SRC / "studio" / "client").rglob("*.rs")):
        txt = rs.read_text(encoding="utf-8", errors="ignore")
        rel_p = rs.relative_to(ROOT).as_posix()
        for m in re.finditer(r"Color32::from_rgb(?:a)?", txt):
            ln = txt[:m.start()].count("\n") + 1
            client_raw_rgb_hits.append(f"{rel_p}:{ln}")

    checks = [
        ("HOVER_TIPS", hover_hits),
        ("CFG_TESTS", cfg_test_hits),
        ("SERDE_ALIASES", serde_alias_hits),
        ("RAW_UI_BYPASSES", raw_ctrl_hits),
        ("RAW_INTERACT_SIZE_BYPASSES", raw_interact_hits),
        ("HARDCODED_FONT_SIZES", hard_font_hits),
        ("HARDCODED_DIALOG_RGB", hard_color_hits),
        ("NON_DIALOGSHELL_FLOATING", area_dialog_hits),
        ("TOML_MISSING_KEYS", missing_toml),
        ("SNAKE_CASE_IDENTIFIERS", snake_ident_hits),
        ("UIKIT_DEAD_PUB_FNS", uikit_dead_pub_fns),
        ("CAD_ALLOW_DEAD_CODE", cad_dead_code_hits),
        ("FAKE_GEOM_PREVIEWS", fake_geom_preview_hits),
        ("ZERO_SERDE_JSON", serde_json_hits),
        ("ZERO_ENGINE_JSON", engine_json_hits),
        ("ZERO_ASSET_JSON", asset_json_hits),
        ("ZERO_RAW_DELETE_ENGINE", raw_delete_engine_hits),
        ("ZERO_CUSTOM_LOOP_GROUPER", custom_loop_grouper_hits),
        ("ZERO_UTF8_MOJIBAKE", mojibake_hits),
        ("ZERO_BC_NAME_GUESSING", bc_guess_hits),
        ("DIALOG_GUIDE_MISSING", dialog_guide_missing),
        ("FORBIDDEN_RESIZE_GRIP", resize_grip_hits),
        ("ZERO_CODE_COMMENTS", code_comment_hits),
        ("ZERO_OFFICE_HARDCODES", office_hardcode_hits),
        ("ZERO_CACHED_GALLEY", cached_galley_hits),
        ("ZERO_CLIENT_RAW_RGB", client_raw_rgb_hits),
    ]
    for label, hits in checks:
        print(f"  {label:28s}: {len(hits)}")
        if hits:
            failures.append(f"{label}={len(hits)} -> {hits[:5]}")
    print(f"  {'TOML_TOTAL_KEYS':28s}: {len(toml_keys)} (mesh_defined={len(defined_mesh_keys)}, used={len(used_mesh_keys)}, reserve={len(unused_toml)})")
    return failures


def load_png(path: pathlib.Path):
    data = path.read_bytes()
    assert data[:8] == b"\x89PNG\r\n\x1a\n"
    pos = 8
    idat = bytearray()
    w = h = ct = 0
    while pos < len(data):
        ln, typ = struct.unpack(">I4s", data[pos : pos + 8])
        chunk = data[pos + 8 : pos + 8 + ln]
        pos += 12 + ln
        if typ == b"IHDR":
            w, h, _bd, ct = struct.unpack(">IIBB", chunk[:10])
        elif typ == b"IDAT":
            idat.extend(chunk)
        elif typ == b"IEND":
            break
    raw = zlib.decompress(bytes(idat))
    bpp = 4 if ct == 6 else 3
    stride = w * bpp
    out = bytearray(h * stride)
    for y in range(h):
        ft = raw[y * (stride + 1)]
        row = bytearray(raw[y * (stride + 1) + 1 : (y + 1) * (stride + 1)])
        prev = out[(y - 1) * stride : y * stride] if y > 0 else bytes(stride)
        for i in range(stride):
            a = row[i - bpp] if i >= bpp else 0
            b = prev[i]
            c = prev[i - bpp] if i >= bpp else 0
            if ft == 1:
                row[i] = (row[i] + a) & 0xFF
            elif ft == 2:
                row[i] = (row[i] + b) & 0xFF
            elif ft == 3:
                row[i] = (row[i] + ((a + b) >> 1)) & 0xFF
            elif ft == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pr = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
                row[i] = (row[i] + pr) & 0xFF
        out[y * stride : (y + 1) * stride] = row
    return w, h, bpp, out


def detect_box_heights(path: pathlib.Path, scan_xs: list[int], y0: int, y1: int) -> list[tuple[int, int, int, int]]:
    w, _h, bpp, buf = load_png(path)
    found: list[tuple[int, int, int, int]] = []

    def is_border(r: int, g: int, b: int) -> bool:
        return (
            (abs(r - 68) <= 6 and abs(g - 80) <= 6 and abs(b - 102) <= 6)
            or (abs(r - 56) <= 8 and abs(g - 166) <= 8 and abs(b - 242) <= 8)
            or (abs(r - 72) <= 8 and abs(g - 201) <= 8 and abs(b - 146) <= 8)
        )

    for x in scan_xs:
        ys: list[int] = []
        for y in range(y0, y1):
            i = (y * w + x) * bpp
            if is_border(buf[i], buf[i + 1], buf[i + 2]):
                il = (y * w + max(0, x - 2)) * bpp
                ir = (y * w + min(w - 1, x + 2)) * bpp
                if is_border(buf[il], buf[il + 1], buf[il + 2]) and is_border(buf[ir], buf[ir + 1], buf[ir + 2]):
                    ys.append(y)
        lines: list[int] = []
        for y in ys:
            if not lines or y > lines[-1] + 2:
                lines.append(y)
        idx = 0
        while idx + 1 < len(lines):
            dh = lines[idx + 1] - lines[idx] + 1
            if 18 <= dh <= 34:
                found.append((x, lines[idx], lines[idx + 1], dh))
                idx += 2
            else:
                idx += 1
    return found


def run_pixel_gate() -> list[str]:
    failures: list[str] = []
    targets = [
        ("22_cfmesh_external_sizing.png", [0.42, 0.50, 0.58], 0.25, 0.72),
        ("23_cfmesh_refinements_aniso.png", [0.42, 0.50, 0.54], 0.25, 0.75),
        ("19_snappy_gap_ami.png", [0.42, 0.50, 0.58], 0.25, 0.75),
    ]
    all_heights: list[int] = []
    for fname, x_fracs, y0_f, y1_f in targets:
        p = SCREENS / fname
        if not p.exists():
            failures.append(f"MISSING_SCREEN={fname}")
            continue
        w, h, _, _ = load_png(p)
        xs = [int(w * xf) for xf in x_fracs]
        boxes = detect_box_heights(p, xs, int(h * y0_f), int(h * y1_f))
        heights = sorted({b[3] for b in boxes})
        all_heights.extend(heights)
        print(f"  PIXEL_CHECK {fname:32s}: boxes={len(boxes)} heights={heights}")
        if not boxes:
            failures.append(f"NO_BOXES_DETECTED={fname}")
        elif len(heights) > 1:
            failures.append(f"HEIGHT_MISMATCH in {fname}: {heights} (boxes={boxes})")
    if all_heights:
        delta = max(all_heights) - min(all_heights)
        print(f"  GLOBAL_HEIGHT_DELTA         : {delta} px (uniform={sorted(set(all_heights))})")
        if delta != 0:
            failures.append(f"GLOBAL_HEIGHT_DELTA={delta}px (heights={sorted(set(all_heights))})")
    return failures


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--screens", action="store_true", help="Also run PNG pixel height uniformity check")
    args = ap.parse_args()

    print("[audit_ui_gate] Running static UI/UX & Reuse-First checks...")
    failures = run_static_gate()
    if args.screens:
        print("[audit_ui_gate] Running PNG pixel height uniformity checks...")
        failures.extend(run_pixel_gate())

    if failures:
        print("\n[audit_ui_gate] FAILED:")
        for f in failures:
            print(f"  - {f}")
        return 1
    print("\n[audit_ui_gate] PASS 100%")
    return 0


if __name__ == "__main__":
    sys.exit(main())
