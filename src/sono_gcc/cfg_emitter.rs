use super::*;

/// Structured CFG callback source emitter (ABI v5).
///
/// Lowers `Execute`, `Execute0`, `If`, `And`, `Or`, `Block`, `Break`, `While`,
/// `DoWhile`, `JumpLoop`, `Switch*`, `Get`/`Set` (via `WatchMemView`), all 80
/// pure scalar/math/easing ops, and delegates remaining runtime/effect ops to
/// `ctx.eval_node`.
#[cfg(windows)]
pub(crate) fn emit_cfg_callback_source(
    nodes: &[EngineNode],
    root: usize,
    fn_name: &str,
) -> Result<String> {
    let mut body = String::new();
    let mut emitter = CfgEmitter {
        nodes,
        block_depth: 0,
        next_tmp: 0,
    };
    let mut pending_evals = 0usize;
    let val = emitter.emit_stmt_expr(root, 0, &mut body, &mut pending_evals)?;
    CfgEmitter::flush_evals(&mut body, &mut pending_evals);
    Ok(format!(
        "pub unsafe extern \"C\" fn {fn_name}(ctx: *mut WatchHostCtx, out: *mut f64) -> i32 {{\n\
         if ctx.is_null() || out.is_null() {{ return 2; }}\n\
         let ctx = &mut *ctx;\n\
         {body}\n\
         *out = watch_single({val});\n\
         0\n}}\n"
    ))
}

#[cfg(windows)]
struct CfgEmitter<'a> {
    nodes: &'a [EngineNode],
    block_depth: usize,
    next_tmp: usize,
}

#[cfg(windows)]
impl<'a> CfgEmitter<'a> {
    fn tmp(&mut self, prefix: &str) -> String {
        let id = self.next_tmp;
        self.next_tmp += 1;
        format!("_{prefix}_{id}")
    }

    #[inline]
    fn flush_evals(out: &mut String, pending_evals: &mut usize) {
        if *pending_evals > 0 {
            let k = *pending_evals;
            out.push_str(&format!(
                "ctx.evaluations += {k}; if ctx.evaluations > ctx.max_evaluations {{ return 2; }}\n"
            ));
            *pending_evals = 0;
        }
    }

    fn const_read_expr(b: i64, slot: &str) -> Option<String> {
        match b {
            10000 => Some(format!(
                "if !ctx.mem.temp.is_null() && {slot} < ctx.mem.temp_len {{ watch_single(*ctx.mem.temp.add({slot})) }} else {{ match watch_read(ctx, {b}, {slot}) {{ Ok(v) => v, Err(_) => return 2 }} }}"
            )),
            4000 => Some(format!(
                "if ctx.mem.entity_mem_block == 4000 && !ctx.mem.entity_mem.is_null() && {slot} < ctx.mem.entity_mem_len {{ watch_single(*ctx.mem.entity_mem.add({slot})) }} else {{ match watch_read(ctx, {b}, {slot}) {{ Ok(v) => v, Err(_) => return 2 }} }}"
            )),
            4001 => Some(format!(
                "if !ctx.mem.entity_data_row.is_null() && {slot} < ctx.mem.entity_data_row_len {{ watch_single(*ctx.mem.entity_data_row.add({slot})) }} else {{ match watch_read(ctx, {b}, {slot}) {{ Ok(v) => v, Err(_) => return 2 }} }}"
            )),
            4002 => Some(format!(
                "if !ctx.mem.entity_shared_row.is_null() && {slot} < ctx.mem.entity_shared_row_len {{ watch_single(*ctx.mem.entity_shared_row.add({slot})) }} else {{ match watch_read(ctx, {b}, {slot}) {{ Ok(v) => v, Err(_) => return 2 }} }}"
            )),
            4101 => Some(format!(
                "if !ctx.mem.entity_data.is_null() && {slot} < ctx.mem.entity_data_len {{ watch_single(*ctx.mem.entity_data.add({slot})) }} else {{ match watch_read(ctx, {b}, {slot}) {{ Ok(v) => v, Err(_) => return 2 }} }}"
            )),
            4102 => Some(format!(
                "if !ctx.mem.entity_shared.is_null() && {slot} < ctx.mem.entity_shared_len {{ watch_single(*ctx.mem.entity_shared.add({slot})) }} else {{ match watch_read(ctx, {b}, {slot}) {{ Ok(v) => v, Err(_) => return 2 }} }}"
            )),
            4103 => Some(format!(
                "if !ctx.mem.entity_info.is_null() && {slot} < ctx.mem.entity_info_len {{ watch_single(*ctx.mem.entity_info.add({slot})) }} else {{ match watch_read(ctx, {b}, {slot}) {{ Ok(v) => v, Err(_) => return 2 }} }}"
            )),
            3000 => Some(format!(
                "if !ctx.mem.engine_rom.is_null() && {slot} < ctx.mem.engine_rom_len {{ watch_single(*ctx.mem.engine_rom.add({slot})) }} else {{ match watch_read(ctx, {b}, {slot}) {{ Ok(v) => v, Err(_) => return 2 }} }}"
            )),
            1004 => Some(format!(
                "if !ctx.mem.runtime_bg.is_null() && {slot} < ctx.mem.runtime_bg_len {{ watch_single(*ctx.mem.runtime_bg.add({slot})) }} else {{ match watch_read(ctx, {b}, {slot}) {{ Ok(v) => v, Err(_) => return 2 }} }}"
            )),
            _ => None,
        }
    }

    fn const_write_stmt(b: i64, slot: &str, val: &str) -> String {
        match b {
            10000 => format!(
                "if !ctx.mem.temp.is_null() && {slot} < ctx.mem.temp_len {{ *ctx.mem.temp.add({slot}) = {val}; }} else if watch_write(ctx, {b}, {slot}, {val}).is_err() {{ return 2; }}\n"
            ),
            4000 => format!(
                "if ctx.mem.entity_mem_block == 4000 && !ctx.mem.entity_mem.is_null() && {slot} < ctx.mem.entity_mem_len {{ *ctx.mem.entity_mem.add({slot}) = {val}; }} else if watch_write(ctx, {b}, {slot}, {val}).is_err() {{ return 2; }}\n"
            ),
            4102 => format!(
                "if ctx.mem.entity_shared_writable != 0 && !ctx.mem.entity_shared.is_null() && {slot} < ctx.mem.entity_shared_len {{ *ctx.mem.entity_shared.add({slot}) = {val}; }} else if watch_write(ctx, {b}, {slot}, {val}).is_err() {{ return 2; }}\n"
            ),
            _ => format!("if watch_write(ctx, {b}, {slot}, {val}).is_err() {{ return 2; }}\n"),
        }
    }

    fn const_mem_idx_expr(b: i64, idx_expr: &str) -> String {
        if matches!(b, 4000..=4002) {
            format!("match watch_mem_idx({b}, {idx_expr}) {{ Ok(v) => v, Err(_) => return 2 }}")
        } else {
            format!("match watch_idx({idx_expr}) {{ Ok(v) => Some(v), Err(_) => return 2 }}")
        }
    }

    fn emit_stmt_expr(
        &mut self,
        index: usize,
        depth: usize,
        out: &mut String,
        pending_evals: &mut usize,
    ) -> Result<String> {
        if depth >= MAX_REGION_DEPTH {
            bail!("CFG callback exceeded max lowering depth at node {index}");
        }
        let node = self
            .nodes
            .get(index)
            .with_context(|| format!("missing Watch node {index}"))?;
        if is_numeric(node) {
            let value = node
                .value
                .as_ref()
                .and_then(|v| v.as_f64())
                .map(|v| f64::from(v as f32))
                .with_context(|| format!("invalid numeric Watch node {index}"))?;
            *pending_evals += 1;
            return Ok(format!("f64::from_bits({:#x})", value.to_bits()));
        }
        let Some(name) = node.func.as_deref() else {
            Self::flush_evals(out, pending_evals);
            let t = self.tmp("ev");
            out.push_str(&format!(
                "let mut {t} = 0.0_f64; if (ctx.eval_node)(ctx, {index}, &mut {t}) != 0 {{ return 2; }} let {t} = watch_single({t});\n"
            ));
            return Ok(t);
        };
        let args = child_indices(node, index)?;
        match name {
            "Execute0" => {
                *pending_evals += 1;
                Ok("0.0_f64".to_owned())
            }
            "Execute" => {
                *pending_evals += 1;
                let last = self.tmp("ex");
                out.push_str(&format!("let mut {last} = 0.0_f64;\n"));
                let label = self.tmp("exl");
                out.push_str(&format!("'{label}: loop {{\n"));
                for child in args {
                    let cv = self.emit_stmt_expr(child, depth + 1, out, pending_evals)?;
                    Self::flush_evals(out, pending_evals);
                    out.push_str(&format!(
                        "{last} = {cv}; if ctx.break_target != 0 {{ break '{label}; }}\n"
                    ));
                }
                Self::flush_evals(out, pending_evals);
                out.push_str(&format!("break '{label}; }}\n"));
                Ok(last)
            }
            "If" if args.len() == 3 => {
                *pending_evals += 1;
                let cond = self.emit_stmt_expr(args[0], depth + 1, out, pending_evals)?;
                Self::flush_evals(out, pending_evals);
                let mut then_buf = String::new();
                let mut then_evals = 0usize;
                let then_v =
                    self.emit_stmt_expr(args[1], depth + 1, &mut then_buf, &mut then_evals)?;
                Self::flush_evals(&mut then_buf, &mut then_evals);
                let mut else_buf = String::new();
                let mut else_evals = 0usize;
                let else_v =
                    self.emit_stmt_expr(args[2], depth + 1, &mut else_buf, &mut else_evals)?;
                Self::flush_evals(&mut else_buf, &mut else_evals);
                let res = self.tmp("ifv");
                out.push_str(&format!(
                    "let {res} = if {cond} != 0.0 {{\n{then_buf}{then_v}\n}} else {{\n{else_buf}{else_v}\n}};\n"
                ));
                Ok(res)
            }
            "And" => {
                *pending_evals += 1;
                Self::flush_evals(out, pending_evals);
                let res = self.tmp("andv");
                let label = self.tmp("and");
                out.push_str(&format!("let mut {res} = 1.0_f64;\n'{label}: loop {{\n"));
                for child in args {
                    let cv = self.emit_stmt_expr(child, depth + 1, out, pending_evals)?;
                    Self::flush_evals(out, pending_evals);
                    out.push_str(&format!(
                        "{res} = {cv}; if ctx.break_target != 0 || {res} == 0.0 {{ if ctx.break_target == 0 {{ {res} = 0.0_f64; }} break '{label}; }}\n"
                    ));
                }
                out.push_str("break; }\n");
                Ok(res)
            }
            "Or" => {
                *pending_evals += 1;
                Self::flush_evals(out, pending_evals);
                let res = self.tmp("orv");
                let label = self.tmp("or");
                out.push_str(&format!("let mut {res} = 0.0_f64;\n'{label}: loop {{\n"));
                for child in args {
                    let cv = self.emit_stmt_expr(child, depth + 1, out, pending_evals)?;
                    Self::flush_evals(out, pending_evals);
                    out.push_str(&format!(
                        "{res} = {cv}; if ctx.break_target != 0 || {res} != 0.0 {{ break '{label}; }}\n"
                    ));
                }
                out.push_str("break; }\n");
                Ok(res)
            }
            "Block" if args.len() == 1 => {
                *pending_evals += 1;
                Self::flush_evals(out, pending_evals);
                self.block_depth += 1;
                let my_depth = self.block_depth;
                out.push_str("ctx.block_depth += 1;\n");
                let bv = self.emit_stmt_expr(args[0], depth + 1, out, pending_evals)?;
                Self::flush_evals(out, pending_evals);
                self.block_depth -= 1;
                let res = self.tmp("blk");
                out.push_str(&format!(
                    "ctx.block_depth -= 1;\nlet {res} = if ctx.break_target == {my_depth} {{ ctx.break_target = 0; ctx.break_value }} else {{ {bv} }};\n"
                ));
                Ok(res)
            }
            "Break" if args.len() == 2 => {
                *pending_evals += 1;
                let count_v = self.emit_stmt_expr(args[0], depth + 1, out, pending_evals)?;
                let val_v = self.emit_stmt_expr(args[1], depth + 1, out, pending_evals)?;
                Self::flush_evals(out, pending_evals);
                let cur = self.block_depth;
                out.push_str(&format!(
                    "let _levels = (({count_v}) as isize).max(1) as usize; let _cur: usize = {cur}; ctx.break_target = _cur.saturating_sub(_levels.saturating_sub(1)).max(1); ctx.break_value = watch_single({val_v});\n"
                ));
                Ok("ctx.break_value".to_owned())
            }
            "While" | "DoWhile" if args.len() == 2 => {
                *pending_evals += 1;
                Self::flush_evals(out, pending_evals);
                // A loop is a Break level, like Block (Testing VM).
                self.block_depth += 1;
                let my_depth = self.block_depth;
                out.push_str("ctx.block_depth += 1;\nloop {\n");
                let (first, second) = (args[0], args[1]);
                if name == "While" {
                    let cv = self.emit_stmt_expr(first, depth + 1, out, pending_evals)?;
                    Self::flush_evals(out, pending_evals);
                    out.push_str(&format!(
                        "if ctx.break_target != 0 || {cv} == 0.0 {{ break; }}\n"
                    ));
                    let _ = self.emit_stmt_expr(second, depth + 1, out, pending_evals)?;
                    Self::flush_evals(out, pending_evals);
                    out.push_str("if ctx.break_target != 0 { break; }\n}\n");
                } else {
                    let _ = self.emit_stmt_expr(first, depth + 1, out, pending_evals)?;
                    Self::flush_evals(out, pending_evals);
                    out.push_str("if ctx.break_target != 0 { break; }\n");
                    let cv = self.emit_stmt_expr(second, depth + 1, out, pending_evals)?;
                    Self::flush_evals(out, pending_evals);
                    out.push_str(&format!(
                        "if ctx.break_target != 0 || {cv} == 0.0 {{ break; }}\n}}\n"
                    ));
                }
                self.block_depth -= 1;
                let res = self.tmp("loop");
                out.push_str(&format!(
                    "ctx.block_depth -= 1;\nlet {res} = if ctx.break_target == {my_depth} {{ ctx.break_target = 0; ctx.break_value }} else {{ 0.0_f64 }};\n"
                ));
                Ok(res)
            }
            "Get" if args.len() == 2 => {
                if let (Some(b), Some(s)) = (self.const_int(args[0]), self.const_slot(args[1])) {
                    if let Some(expr) = Self::const_read_expr(b, &s.to_string()) {
                        *pending_evals += 3;
                        let t = self.tmp("g");
                        out.push_str(&format!("let {t} = {expr};\n"));
                        return Ok(t);
                    }
                }
                *pending_evals += 1;
                let bv = self.emit_stmt_expr(args[0], depth + 1, out, pending_evals)?;
                let sv = self.emit_stmt_expr(args[1], depth + 1, out, pending_evals)?;
                let t = self.tmp("g");
                out.push_str(&format!(
                    "let {t} = match (watch_int({bv}).ok(), watch_idx({sv}).ok()) {{ (Some(_b), Some(_s)) => match watch_read(ctx, _b, _s) {{ Ok(v) => v, Err(_) => return 2 }}, _ => 0.0_f64 }};\n"
                ));
                Ok(t)
            }
            "GetShifted" if args.len() == 4 => {
                *pending_evals += 1;
                let const_b = self.const_int(args[0]);
                let bv = if const_b.is_some() {
                    *pending_evals += 1;
                    String::new()
                } else {
                    self.emit_stmt_expr(args[0], depth + 1, out, pending_evals)?
                };
                let x = self.emit_stmt_expr(args[1], depth + 1, out, pending_evals)?;
                let y = self.emit_stmt_expr(args[2], depth + 1, out, pending_evals)?;
                let st = self.emit_stmt_expr(args[3], depth + 1, out, pending_evals)?;
                let t = self.tmp("gs");
                if let Some(b) = const_b {
                    if let Some(rd) = Self::const_read_expr(b, "_s") {
                        out.push_str(&format!(
                            "let {t} = match watch_idx({x} + {y} * {st}).ok() {{ Some(_s) => {rd}, None => 0.0_f64 }};\n"
                        ));
                        return Ok(t);
                    }
                }
                out.push_str(&format!(
                    "let {t} = match (watch_int({bv}).ok(), watch_idx({x} + {y} * {st}).ok()) {{ (Some(_b), Some(_s)) => match watch_read(ctx, _b, _s) {{ Ok(v) => v, Err(_) => return 2 }}, _ => 0.0_f64 }};\n"
                ));
                Ok(t)
            }
            "Set" if args.len() == 3 => {
                if let (Some(b), Some(s)) = (self.const_int(args[0]), self.const_slot(args[1])) {
                    *pending_evals += 3;
                    let val_v = self.emit_stmt_expr(args[2], depth + 1, out, pending_evals)?;
                    Self::flush_evals(out, pending_evals);
                    let t = self.tmp("sv");
                    out.push_str(&format!("let {t} = watch_single({val_v});\n"));
                    out.push_str(&Self::const_write_stmt(b, &s.to_string(), &t));
                    return Ok(t);
                }
                *pending_evals += 1;
                let bv = self.emit_stmt_expr(args[0], depth + 1, out, pending_evals)?;
                let sv = self.emit_stmt_expr(args[1], depth + 1, out, pending_evals)?;
                let val_v = self.emit_stmt_expr(args[2], depth + 1, out, pending_evals)?;
                Self::flush_evals(out, pending_evals);
                let t = self.tmp("sv");
                out.push_str(&format!(
                    "let _b = match watch_int({bv}) {{ Ok(v) => v, Err(_) => return 2 }}; let _si = match watch_mem_idx(_b, {sv}) {{ Ok(v) => v, Err(_) => return 2 }}; let {t} = watch_single({val_v}); if let Some(_s) = _si {{ if watch_write(ctx, _b, _s, {t}).is_err() {{ return 2; }} }}\n"
                ));
                Ok(t)
            }
            "SetShifted" if args.len() == 5 => {
                *pending_evals += 1;
                let const_b = self.const_int(args[0]);
                let bv = if const_b.is_some() {
                    *pending_evals += 1;
                    String::new()
                } else {
                    self.emit_stmt_expr(args[0], depth + 1, out, pending_evals)?
                };
                let x = self.emit_stmt_expr(args[1], depth + 1, out, pending_evals)?;
                let y = self.emit_stmt_expr(args[2], depth + 1, out, pending_evals)?;
                let st = self.emit_stmt_expr(args[3], depth + 1, out, pending_evals)?;
                let val_v = self.emit_stmt_expr(args[4], depth + 1, out, pending_evals)?;
                Self::flush_evals(out, pending_evals);
                let t = self.tmp("ssv");
                if let Some(b) = const_b {
                    let idx_m = Self::const_mem_idx_expr(b, &format!("{x} + {y} * {st}"));
                    let ws = Self::const_write_stmt(b, "_s", &t);
                    out.push_str(&format!(
                        "let _si = {idx_m}; let {t} = watch_single({val_v}); if let Some(_s) = _si {{ {ws} }}\n"
                    ));
                    return Ok(t);
                }
                out.push_str(&format!(
                    "let _b = match watch_int({bv}) {{ Ok(v) => v, Err(_) => return 2 }}; let _si = match watch_mem_idx(_b, {x} + {y} * {st}) {{ Ok(v) => v, Err(_) => return 2 }}; let {t} = watch_single({val_v}); if let Some(_s) = _si {{ if watch_write(ctx, _b, _s, {t}).is_err() {{ return 2; }} }}\n"
                ));
                Ok(t)
            }
            "SetAdd" | "SetSubtract" | "SetMultiply" | "SetDivide" | "SetMod" | "SetRem"
            | "SetPower"
                if args.len() == 3 =>
            {
                let op_expr = compound_op_expr(name);
                if let (Some(b), Some(s)) = (self.const_int(args[0]), self.const_slot(args[1])) {
                    if let Some(rd) = Self::const_read_expr(b, &s.to_string()) {
                        *pending_evals += 3;
                        let t_old = self.tmp("old");
                        out.push_str(&format!("let {t_old} = {rd};\n"));
                        let val_v = self.emit_stmt_expr(args[2], depth + 1, out, pending_evals)?;
                        Self::flush_evals(out, pending_evals);
                        let t_res = self.tmp("cres");
                        let op_r = op_expr.replace("_old", &t_old).replace("_val", &val_v);
                        out.push_str(&format!("let {t_res} = watch_single({op_r});\n"));
                        out.push_str(&Self::const_write_stmt(b, &s.to_string(), &t_res));
                        return Ok(t_res);
                    }
                }
                *pending_evals += 1;
                let bv = self.emit_stmt_expr(args[0], depth + 1, out, pending_evals)?;
                let sv = self.emit_stmt_expr(args[1], depth + 1, out, pending_evals)?;
                let t_old = self.tmp("old");
                let t_b = self.tmp("cb");
                let t_si = self.tmp("csi");
                out.push_str(&format!(
                    "let {t_b} = match watch_int({bv}) {{ Ok(v) => v, Err(_) => return 2 }}; let {t_si} = match watch_mem_idx({t_b}, {sv}) {{ Ok(v) => v, Err(_) => return 2 }}; let {t_old} = match {t_si} {{ Some(_s) => match watch_read(ctx, {t_b}, _s) {{ Ok(v) => v, Err(_) => return 2 }}, None => 0.0_f64 }};\n"
                ));
                let val_v = self.emit_stmt_expr(args[2], depth + 1, out, pending_evals)?;
                Self::flush_evals(out, pending_evals);
                let t_res = self.tmp("cres");
                let op_r = op_expr.replace("_old", &t_old).replace("_val", &val_v);
                out.push_str(&format!(
                    "let {t_res} = watch_single({op_r}); if let Some(_s) = {t_si} {{ if watch_write(ctx, {t_b}, _s, {t_res}).is_err() {{ return 2; }} }}\n"
                ));
                Ok(t_res)
            }
            "IncrementPre" | "IncrementPost" | "DecrementPre" | "DecrementPost"
                if args.len() == 2 =>
            {
                let is_inc = name.starts_with("Increment");
                let is_pre = name.contains("Pre");
                let delta = if is_inc { "+ 1.0_f64" } else { "- 1.0_f64" };
                if let (Some(b), Some(s)) = (self.const_int(args[0]), self.const_slot(args[1])) {
                    if let Some(rd) = Self::const_read_expr(b, &s.to_string()) {
                        *pending_evals += 3;
                        Self::flush_evals(out, pending_evals);
                        let t_old = self.tmp("old");
                        let t_new = self.tmp("new");
                        out.push_str(&format!(
                            "let {t_old} = {rd}; let {t_new} = watch_single({t_old} {delta});\n"
                        ));
                        out.push_str(&Self::const_write_stmt(b, &s.to_string(), &t_new));
                        return Ok(if is_pre { t_old } else { t_new });
                    }
                }
                *pending_evals += 1;
                let bv = self.emit_stmt_expr(args[0], depth + 1, out, pending_evals)?;
                let sv = self.emit_stmt_expr(args[1], depth + 1, out, pending_evals)?;
                Self::flush_evals(out, pending_evals);
                let t_old = self.tmp("old");
                let t_new = self.tmp("new");
                out.push_str(&format!(
                    "let _b = match watch_int({bv}) {{ Ok(v) => v, Err(_) => return 2 }}; let _si = match watch_mem_idx(_b, {sv}) {{ Ok(v) => v, Err(_) => return 2 }}; let {t_old} = match _si {{ Some(_s) => match watch_read(ctx, _b, _s) {{ Ok(v) => v, Err(_) => return 2 }}, None => 0.0_f64 }}; let {t_new} = watch_single({t_old} {delta}); if let Some(_s) = _si {{ if watch_write(ctx, _b, _s, {t_new}).is_err() {{ return 2; }} }}\n"
                ));
                Ok(if is_pre { t_old } else { t_new })
            }
            "Switch" | "SwitchWithDefault" | "SwitchInteger" | "SwitchIntegerWithDefault"
                if !args.is_empty() =>
            {
                *pending_evals += 1;
                let has_default = matches!(name, "SwitchWithDefault" | "SwitchIntegerWithDefault");
                let is_int = matches!(name, "SwitchInteger" | "SwitchIntegerWithDefault");
                let disc_v = self.emit_stmt_expr(args[0], depth + 1, out, pending_evals)?;
                let mut rest = &args[1..];
                let default_node = if has_default {
                    let last = *rest.last().unwrap();
                    rest = &rest[..rest.len() - 1];
                    Some(last)
                } else {
                    None
                };
                if rest.len() % 2 != 0 {
                    Self::flush_evals(out, pending_evals);
                    let t = self.tmp("swfb");
                    out.push_str(&format!(
                        "let mut {t} = 0.0_f64; if (ctx.eval_node)(ctx, {index}, &mut {t}) != 0 {{ return 2; }} let {t} = watch_single({t});\n"
                    ));
                    return Ok(t);
                }
                Self::flush_evals(out, pending_evals);
                let disc_var = self.tmp("sw");
                let label = self.tmp("swl");
                out.push_str(&format!(
                    "let {disc_var} = watch_single({disc_v}){};\nlet {disc_var}_out = '{label}: loop {{\n",
                    if is_int { ".trunc()" } else { "" }
                ));
                for pair in rest.chunks_exact(2) {
                    let mut case_buf = String::new();
                    let mut case_evals = 0usize;
                    let cv =
                        self.emit_stmt_expr(pair[0], depth + 1, &mut case_buf, &mut case_evals)?;
                    Self::flush_evals(&mut case_buf, &mut case_evals);
                    let mut body_buf = String::new();
                    let mut body_evals = 0usize;
                    let bv =
                        self.emit_stmt_expr(pair[1], depth + 1, &mut body_buf, &mut body_evals)?;
                    Self::flush_evals(&mut body_buf, &mut body_evals);
                    let cmp_rhs = if is_int {
                        format!("watch_single({cv}).trunc()")
                    } else {
                        format!("watch_single({cv})")
                    };
                    out.push_str(&format!(
                        "{case_buf}if {disc_var} == {cmp_rhs} {{ {body_buf}break '{label} {bv}; }}\n"
                    ));
                }
                if let Some(def) = default_node {
                    let mut def_buf = String::new();
                    let mut def_evals = 0usize;
                    let dv = self.emit_stmt_expr(def, depth + 1, &mut def_buf, &mut def_evals)?;
                    Self::flush_evals(&mut def_buf, &mut def_evals);
                    out.push_str(&format!("{def_buf}break '{label} {dv};\n}};\n"));
                } else {
                    out.push_str(&format!("break '{label} 0.0_f64;\n}};\n"));
                }
                Ok(format!("{disc_var}_out"))
            }
            _ => {
                if !is_vm_cut_function(name) && NATIVE_FUNCTION_NAMES.binary_search(&name).is_ok() {
                    if let Ok(used) = used_children(name, &args) {
                        *pending_evals += 1;
                        let mut var_names = Vec::with_capacity(used.len());
                        for child in used {
                            let v = self.emit_stmt_expr(child, depth + 1, out, pending_evals)?;
                            var_names.push(v);
                        }
                        if let Ok(pure_expr) = apply_pure_op(name, &var_names) {
                            let t = self.tmp("p");
                            out.push_str(&format!("let {t} = watch_single({pure_expr});\n"));
                            return Ok(t);
                        }
                    }
                }
                Self::flush_evals(out, pending_evals);
                let t = self.tmp("fb");
                out.push_str(&format!(
                    "let mut {t} = 0.0_f64; if (ctx.eval_node)(ctx, {index}, &mut {t}) != 0 {{ return 2; }} let {t} = watch_single({t});\n"
                ));
                Ok(t)
            }
        }
    }

    fn const_int(&self, index: usize) -> Option<i64> {
        let node = self.nodes.get(index)?;
        let v = node.value.as_ref().and_then(|v| v.as_f64())?;
        if !v.is_finite()
            || v.fract() != 0.0
            || v < i64::MIN as f64
            || v >= 9_223_372_036_854_775_808.0
        {
            return None;
        }
        Some(v as i64)
    }

    fn const_slot(&self, index: usize) -> Option<usize> {
        let v = self.const_int(index)?;
        usize::try_from(v).ok()
    }

    #[allow(dead_code)]
    fn eval_tick() -> &'static str {
        "ctx.evaluations += 1; if ctx.evaluations > ctx.max_evaluations { return Err(2); }"
    }

    #[allow(dead_code)]
    fn emit_node(&mut self, index: usize, depth: usize) -> Result<String> {
        if depth >= MAX_REGION_DEPTH {
            bail!("CFG callback exceeded max lowering depth at node {index}");
        }
        let node = self
            .nodes
            .get(index)
            .with_context(|| format!("missing Watch node {index}"))?;
        if is_numeric(node) {
            let value = node
                .value
                .as_ref()
                .and_then(|v| v.as_f64())
                .map(|v| f64::from(v as f32))
                .with_context(|| format!("invalid numeric Watch node {index}"))?;
            return Ok(format!(
                "{{ {} Ok::<f64, i32>(f64::from_bits({:#x})) }}",
                Self::eval_tick(),
                value.to_bits()
            ));
        }
        let Some(name) = node.func.as_deref() else {
            return Ok(format!(
                "{{ let mut v = 0.0_f64; if (ctx.eval_node)(ctx, {index}, &mut v) != 0 {{ return Err(2); }} Ok::<f64, i32>(watch_single(v)) }}"
            ));
        };
        let args = child_indices(node, index)?;
        match name {
            "Execute0" => Ok(format!(
                "{{ {} Ok::<f64, i32>(0.0_f64) }}",
                Self::eval_tick()
            )),
            "Execute" => {
                let mut body = format!("{{ {} let mut _last = 0.0_f64;\n", Self::eval_tick());
                for child in args {
                    let c_expr = self.emit_node(child, depth + 1)?;
                    body.push_str(&format!(
                        "_last = ({c_expr})?;\n if ctx.break_target != 0 {{ break; }}\n"
                    ));
                }
                // Wrap in a single-iteration loop so `break` exits cleanly.
                Ok(format!(
                    "{{ {} let mut _last = 0.0_f64; loop {{\n{} break;\n}} Ok::<f64, i32>(_last) }}",
                    Self::eval_tick(),
                    body.lines()
                        .skip(1)
                        .collect::<Vec<_>>()
                        .join("\n")
                ))
            }
            "If" if args.len() == 3 => {
                let cond = self.emit_node(args[0], depth + 1)?;
                let then_b = self.emit_node(args[1], depth + 1)?;
                let else_b = self.emit_node(args[2], depth + 1)?;
                Ok(format!(
                    "{{ {} let _c = ({cond})?; if _c != 0.0 {{ {then_b} }} else {{ {else_b} }} }}",
                    Self::eval_tick()
                ))
            }
            "And" => {
                let label = self.tmp("and");
                let mut safe = format!(
                    "{{ {} let mut _res = 1.0_f64; '{label}: loop {{\n",
                    Self::eval_tick()
                );
                for child in args {
                    let c_expr = self.emit_node(child, depth + 1)?;
                    safe.push_str(&format!(
                        "_res = ({c_expr})?; if ctx.break_target != 0 || _res == 0.0 {{ if ctx.break_target == 0 {{ _res = 0.0_f64; }} break '{label}; }}\n"
                    ));
                }
                safe.push_str("break; } Ok::<f64, i32>(_res) }");
                Ok(safe)
            }
            "Or" => {
                let label = self.tmp("or");
                let mut safe = format!(
                    "{{ {} let mut _res = 0.0_f64; '{label}: loop {{\n",
                    Self::eval_tick()
                );
                for child in args {
                    let c_expr = self.emit_node(child, depth + 1)?;
                    safe.push_str(&format!(
                        "_res = ({c_expr})?; if ctx.break_target != 0 || _res != 0.0 {{ break '{label}; }}\n"
                    ));
                }
                safe.push_str(
                    "break; } Ok::<f64, i32>(if _res == 0.0 { 0.0_f64 } else { _res }) }",
                );
                Ok(safe)
            }
            "Block" if args.len() == 1 => {
                self.block_depth += 1;
                let my_depth = self.block_depth;
                let body = self.emit_node(args[0], depth + 1)?;
                self.block_depth -= 1;
                Ok(format!(
                    "{{ {} ctx.block_depth += 1; let _v = ({body})?; ctx.block_depth -= 1; if ctx.break_target == {my_depth} {{ ctx.break_target = 0; Ok::<f64, i32>(ctx.break_value) }} else {{ Ok::<f64, i32>(_v) }} }}",
                    Self::eval_tick()
                ))
            }
            "Break" if args.len() == 2 => {
                let count_expr = self.emit_node(args[0], depth + 1)?;
                let value_expr = self.emit_node(args[1], depth + 1)?;
                Ok(format!(
                    "{{ {} let _levels = (({count_expr})? as isize).max(1) as usize; let _val = ({value_expr})?; let _cur: usize = {}; ctx.break_target = _cur.saturating_sub(_levels.saturating_sub(1)).max(1); ctx.break_value = watch_single(_val); Ok::<f64, i32>(ctx.break_value) }}",
                    Self::eval_tick(),
                    self.block_depth
                ))
            }
            "While" | "DoWhile" if args.len() == 2 => {
                self.block_depth += 1;
                let my_depth = self.block_depth;
                let first = self.emit_node(args[0], depth + 1)?;
                let second = self.emit_node(args[1], depth + 1)?;
                self.block_depth -= 1;
                let step = if name == "While" {
                    format!("let _c = ({first})?; if ctx.break_target != 0 || _c == 0.0 {{ break; }} let _ = ({second})?; if ctx.break_target != 0 {{ break; }}")
                } else {
                    format!("let _ = ({first})?; if ctx.break_target != 0 {{ break; }} let _c = ({second})?; if ctx.break_target != 0 || _c == 0.0 {{ break; }}")
                };
                Ok(format!(
                    "{{ {} ctx.block_depth += 1; loop {{ {step} }} ctx.block_depth -= 1; if ctx.break_target == {my_depth} {{ ctx.break_target = 0; Ok::<f64, i32>(ctx.break_value) }} else {{ Ok::<f64, i32>(0.0_f64) }} }}",
                    Self::eval_tick()
                ))
            }
            "Get" if args.len() == 2 => {
                if let (Some(b), Some(s)) = (self.const_int(args[0]), self.const_slot(args[1])) {
                    let fast_read = match b {
                        10000 => Some(format!(
                            "if !ctx.mem.temp.is_null() && {s} < ctx.mem.temp_len {{ Ok::<f64, i32>(watch_single(*ctx.mem.temp.add({s}))) }} else {{ watch_read(ctx, {b}, {s}) }}"
                        )),
                        4000 => Some(format!(
                            "if ctx.mem.entity_mem_block == 4000 && !ctx.mem.entity_mem.is_null() && {s} < ctx.mem.entity_mem_len {{ Ok::<f64, i32>(watch_single(*ctx.mem.entity_mem.add({s}))) }} else {{ watch_read(ctx, {b}, {s}) }}"
                        )),
                        4001 => Some(format!(
                            "if !ctx.mem.entity_data_row.is_null() && {s} < ctx.mem.entity_data_row_len {{ Ok::<f64, i32>(watch_single(*ctx.mem.entity_data_row.add({s}))) }} else {{ watch_read(ctx, {b}, {s}) }}"
                        )),
                        4002 => Some(format!(
                            "if !ctx.mem.entity_shared_row.is_null() && {s} < ctx.mem.entity_shared_row_len {{ Ok::<f64, i32>(watch_single(*ctx.mem.entity_shared_row.add({s}))) }} else {{ watch_read(ctx, {b}, {s}) }}"
                        )),
                        4101 => Some(format!(
                            "if !ctx.mem.entity_data.is_null() && {s} < ctx.mem.entity_data_len {{ Ok::<f64, i32>(watch_single(*ctx.mem.entity_data.add({s}))) }} else {{ watch_read(ctx, {b}, {s}) }}"
                        )),
                        4102 => Some(format!(
                            "if !ctx.mem.entity_shared.is_null() && {s} < ctx.mem.entity_shared_len {{ Ok::<f64, i32>(watch_single(*ctx.mem.entity_shared.add({s}))) }} else {{ watch_read(ctx, {b}, {s}) }}"
                        )),
                        4103 => Some(format!(
                            "if !ctx.mem.entity_info.is_null() && {s} < ctx.mem.entity_info_len {{ Ok::<f64, i32>(watch_single(*ctx.mem.entity_info.add({s}))) }} else {{ watch_read(ctx, {b}, {s}) }}"
                        )),
                        3000 => Some(format!(
                            "if !ctx.mem.engine_rom.is_null() && {s} < ctx.mem.engine_rom_len {{ Ok::<f64, i32>(watch_single(*ctx.mem.engine_rom.add({s}))) }} else {{ watch_read(ctx, {b}, {s}) }}"
                        )),
                        1004 => Some(format!(
                            "if !ctx.mem.runtime_bg.is_null() && {s} < ctx.mem.runtime_bg_len {{ Ok::<f64, i32>(watch_single(*ctx.mem.runtime_bg.add({s}))) }} else {{ watch_read(ctx, {b}, {s}) }}"
                        )),
                        _ => None,
                    };
                    if let Some(expr) = fast_read {
                        return Ok(format!(
                            "{{ ctx.evaluations += 3; if ctx.evaluations > ctx.max_evaluations {{ return Err(2); }} {expr} }}"
                        ));
                    }
                }
                let block_expr = self.emit_node(args[0], depth + 1)?;
                let slot_expr = self.emit_node(args[1], depth + 1)?;
                Ok(format!(
                    "{{ {} let _bv = ({block_expr})?; let _sv = ({slot_expr})?; match (watch_int(_bv).ok(), watch_idx(_sv).ok()) {{ (Some(_b), Some(_s)) => watch_read(ctx, _b, _s), _ => Ok::<f64, i32>(0.0_f64) }} }}",
                    Self::eval_tick()
                ))
            }
            "GetShifted" if args.len() == 4 => {
                let e0 = self.emit_node(args[0], depth + 1)?;
                let e1 = self.emit_node(args[1], depth + 1)?;
                let e2 = self.emit_node(args[2], depth + 1)?;
                let e3 = self.emit_node(args[3], depth + 1)?;
                Ok(format!(
                    "{{ {} let _bv = ({e0})?; let _x = ({e1})?; let _y = ({e2})?; let _st = ({e3})?; match (watch_int(_bv).ok(), watch_idx(_x + _y * _st).ok()) {{ (Some(_b), Some(_s)) => watch_read(ctx, _b, _s), _ => Ok::<f64, i32>(0.0_f64) }} }}",
                    Self::eval_tick()
                ))
            }
            "GetPointed" if args.len() >= 3 => {
                let e0 = self.emit_node(args[0], depth + 1)?;
                let e1 = self.emit_node(args[1], depth + 1)?;
                let e2 = self.emit_node(args[2], depth + 1)?;
                let mut extras = String::new();
                for &extra in &args[3..] {
                    let ex = self.emit_node(extra, depth + 1)?;
                    extras.push_str(&format!("let _ = ({ex})?; "));
                }
                Ok(format!(
                    "{{ {} let _bv = ({e0})?; let _pi = ({e1})?; let (_pb, _base) = watch_pointed_base(ctx, _bv, _pi)?; let _off = ({e2})?; {extras}match watch_pointed_addr(_pb, _base, _off, false)? {{ Some((_b, _s)) => watch_read(ctx, _b, _s), None => Ok::<f64, i32>(0.0_f64) }} }}",
                    Self::eval_tick()
                ))
            }
            "Set" if args.len() == 3 => {
                if let (Some(b), Some(s)) = (self.const_int(args[0]), self.const_slot(args[1])) {
                    let val_expr = self.emit_node(args[2], depth + 1)?;
                    let fast_write = match b {
                        10000 => Some(format!(
                            "if !ctx.mem.temp.is_null() && {s} < ctx.mem.temp_len {{ *ctx.mem.temp.add({s}) = _v; }} else {{ watch_write(ctx, {b}, {s}, _v)?; }}"
                        )),
                        4000 => Some(format!(
                            "if ctx.mem.entity_mem_block == 4000 && !ctx.mem.entity_mem.is_null() && {s} < ctx.mem.entity_mem_len {{ *ctx.mem.entity_mem.add({s}) = _v; }} else {{ watch_write(ctx, {b}, {s}, _v)?; }}"
                        )),
                        _ => None,
                    };
                    if let Some(write_stmt) = fast_write {
                        return Ok(format!(
                            "{{ ctx.evaluations += 3; if ctx.evaluations > ctx.max_evaluations {{ return Err(2); }} let _v = watch_single(({val_expr})?); {write_stmt} Ok::<f64, i32>(_v) }}"
                        ));
                    }
                }
                let block_expr = self.emit_node(args[0], depth + 1)?;
                let slot_expr = self.emit_node(args[1], depth + 1)?;
                let val_expr = self.emit_node(args[2], depth + 1)?;
                Ok(format!(
                    "{{ {} let _b = watch_int(({block_expr})?)?; let _si = watch_mem_idx(_b, ({slot_expr})?)?; let _v = watch_single(({val_expr})?); if let Some(_s) = _si {{ watch_write(ctx, _b, _s, _v)?; }} Ok::<f64, i32>(_v) }}",
                    Self::eval_tick()
                ))
            }
            "SetShifted" if args.len() == 5 => {
                let e0 = self.emit_node(args[0], depth + 1)?;
                let e1 = self.emit_node(args[1], depth + 1)?;
                let e2 = self.emit_node(args[2], depth + 1)?;
                let e3 = self.emit_node(args[3], depth + 1)?;
                let e4 = self.emit_node(args[4], depth + 1)?;
                Ok(format!(
                    "{{ {} let _b = watch_int(({e0})?)?; let _x = ({e1})?; let _y = ({e2})?; let _st = ({e3})?; let _si = watch_mem_idx(_b, _x + _y * _st)?; let _v = watch_single(({e4})?); if let Some(_s) = _si {{ watch_write(ctx, _b, _s, _v)?; }} Ok::<f64, i32>(_v) }}",
                    Self::eval_tick()
                ))
            }
            "SetPointed" if args.len() >= 4 => {
                let e0 = self.emit_node(args[0], depth + 1)?;
                let e1 = self.emit_node(args[1], depth + 1)?;
                let e2 = self.emit_node(args[2], depth + 1)?;
                let e3 = self.emit_node(args[3], depth + 1)?;
                let mut extras = String::new();
                for &extra in &args[4..] {
                    let ex = self.emit_node(extra, depth + 1)?;
                    extras.push_str(&format!("let _ = ({ex})?; "));
                }
                Ok(format!(
                    "{{ {} let _bv = ({e0})?; let _pi = ({e1})?; let (_pb, _base) = watch_pointed_base(ctx, _bv, _pi)?; let _off = ({e2})?; let _addr = watch_pointed_addr(_pb, _base, _off, true)?; let _old = match _addr {{ Some((_b, _s)) => watch_read(ctx, _b, _s)?, None => 0.0_f64 }}; let _ = _old; let _v = watch_single(({e3})?); {extras}if let Some((_b, _s)) = _addr {{ watch_write(ctx, _b, _s, _v)?; }} Ok::<f64, i32>(_v) }}",
                    Self::eval_tick()
                ))
            }
            "SetAdd" | "SetSubtract" | "SetMultiply" | "SetDivide" | "SetMod" | "SetRem"
            | "SetPower"
                if args.len() == 3 =>
            {
                let e0 = self.emit_node(args[0], depth + 1)?;
                let e1 = self.emit_node(args[1], depth + 1)?;
                let e2 = self.emit_node(args[2], depth + 1)?;
                let op_expr = compound_op_expr(name);
                Ok(format!(
                    "{{ {} let _b = watch_int(({e0})?)?; let _si = watch_mem_idx(_b, ({e1})?)?; let _old = match _si {{ Some(_s) => watch_read(ctx, _b, _s)?, None => 0.0_f64 }}; let _val = ({e2})?; let _res = watch_single({op_expr}); if let Some(_s) = _si {{ watch_write(ctx, _b, _s, _res)?; }} Ok::<f64, i32>(_res) }}",
                    Self::eval_tick()
                ))
            }
            "SetAddShifted" | "SetSubtractShifted" | "SetMultiplyShifted" | "SetDivideShifted"
            | "SetModShifted" | "SetRemShifted" | "SetPowerShifted"
                if args.len() == 5 =>
            {
                let e0 = self.emit_node(args[0], depth + 1)?;
                let e1 = self.emit_node(args[1], depth + 1)?;
                let e2 = self.emit_node(args[2], depth + 1)?;
                let e3 = self.emit_node(args[3], depth + 1)?;
                let e4 = self.emit_node(args[4], depth + 1)?;
                let base_name = &name[..name.len() - "Shifted".len()];
                let op_expr = compound_op_expr(base_name);
                Ok(format!(
                    "{{ {} let _b = watch_int(({e0})?)?; let _x = ({e1})?; let _y = ({e2})?; let _st = ({e3})?; let _si = watch_mem_idx(_b, _x + _y * _st)?; let _old = match _si {{ Some(_s) => watch_read(ctx, _b, _s)?, None => 0.0_f64 }}; let _val = ({e4})?; let _res = watch_single({op_expr}); if let Some(_s) = _si {{ watch_write(ctx, _b, _s, _res)?; }} Ok::<f64, i32>(_res) }}",
                    Self::eval_tick()
                ))
            }
            "SetAddPointed" | "SetSubtractPointed" | "SetMultiplyPointed" | "SetDividePointed"
            | "SetModPointed" | "SetRemPointed" | "SetPowerPointed"
                if args.len() >= 4 =>
            {
                let e0 = self.emit_node(args[0], depth + 1)?;
                let e1 = self.emit_node(args[1], depth + 1)?;
                let e2 = self.emit_node(args[2], depth + 1)?;
                let e3 = self.emit_node(args[3], depth + 1)?;
                let mut extras = String::new();
                for &extra in &args[4..] {
                    let ex = self.emit_node(extra, depth + 1)?;
                    extras.push_str(&format!("let _ = ({ex})?; "));
                }
                let base_name = &name[..name.len() - "Pointed".len()];
                let op_expr = compound_op_expr(base_name);
                Ok(format!(
                    "{{ {} let _bv = ({e0})?; let _pi = ({e1})?; let _off = ({e2})?; let (_pb, _base) = watch_pointed_base(ctx, _bv, _pi)?; let _addr = watch_pointed_addr(_pb, _base, _off, true)?; let _old = match _addr {{ Some((_b, _s)) => watch_read(ctx, _b, _s)?, None => 0.0_f64 }}; let _val = ({e3})?; {extras}let _res = watch_single({op_expr}); if let Some((_b, _s)) = _addr {{ watch_write(ctx, _b, _s, _res)?; }} Ok::<f64, i32>(_res) }}",
                    Self::eval_tick()
                ))
            }
            "IncrementPre" | "IncrementPost" | "DecrementPre" | "DecrementPost"
                if args.len() == 2 =>
            {
                let e0 = self.emit_node(args[0], depth + 1)?;
                let e1 = self.emit_node(args[1], depth + 1)?;
                let is_inc = name.starts_with("Increment");
                let is_pre = name.contains("Pre");
                let delta = if is_inc { "+ 1.0_f64" } else { "- 1.0_f64" };
                let ret = if is_pre { "_old" } else { "_new" };
                Ok(format!(
                    "{{ {} let _b = watch_int(({e0})?)?; let _si = watch_mem_idx(_b, ({e1})?)?; let _old = match _si {{ Some(_s) => watch_read(ctx, _b, _s)?, None => 0.0_f64 }}; let _new = watch_single(_old {delta}); if let Some(_s) = _si {{ watch_write(ctx, _b, _s, _new)?; }} Ok::<f64, i32>({ret}) }}",
                    Self::eval_tick()
                ))
            }
            "IncrementPreShifted"
            | "IncrementPostShifted"
            | "DecrementPreShifted"
            | "DecrementPostShifted"
                if args.len() == 4 =>
            {
                let e0 = self.emit_node(args[0], depth + 1)?;
                let e1 = self.emit_node(args[1], depth + 1)?;
                let e2 = self.emit_node(args[2], depth + 1)?;
                let e3 = self.emit_node(args[3], depth + 1)?;
                let is_inc = name.starts_with("Increment");
                let is_pre = name.contains("Pre");
                let delta = if is_inc { "+ 1.0_f64" } else { "- 1.0_f64" };
                let ret = if is_pre { "_old" } else { "_new" };
                Ok(format!(
                    "{{ {} let _b = watch_int(({e0})?)?; let _x = ({e1})?; let _y = ({e2})?; let _st = ({e3})?; let _si = watch_mem_idx(_b, _x + _y * _st)?; let _old = match _si {{ Some(_s) => watch_read(ctx, _b, _s)?, None => 0.0_f64 }}; let _new = watch_single(_old {delta}); if let Some(_s) = _si {{ watch_write(ctx, _b, _s, _new)?; }} Ok::<f64, i32>({ret}) }}",
                    Self::eval_tick()
                ))
            }
            "IncrementPrePointed"
            | "IncrementPostPointed"
            | "DecrementPrePointed"
            | "DecrementPostPointed"
                if args.len() == 3 =>
            {
                let e0 = self.emit_node(args[0], depth + 1)?;
                let e1 = self.emit_node(args[1], depth + 1)?;
                let e2 = self.emit_node(args[2], depth + 1)?;
                let is_inc = name.starts_with("Increment");
                let is_pre = name.contains("Pre");
                let delta = if is_inc { "+ 1.0_f64" } else { "- 1.0_f64" };
                let ret = if is_pre { "_old" } else { "_new" };
                Ok(format!(
                    "{{ {} let _bv = ({e0})?; let _pi = ({e1})?; let _off = ({e2})?; let (_pb, _base) = watch_pointed_base(ctx, _bv, _pi)?; let _addr = watch_pointed_addr(_pb, _base, _off, true)?; let _old = match _addr {{ Some((_b, _s)) => watch_read(ctx, _b, _s)?, None => 0.0_f64 }}; let _new = watch_single(_old {delta}); if let Some((_b, _s)) = _addr {{ watch_write(ctx, _b, _s, _new)?; }} Ok::<f64, i32>({ret}) }}",
                    Self::eval_tick()
                ))
            }
            "Switch" | "SwitchWithDefault" | "SwitchInteger" | "SwitchIntegerWithDefault"
                if !args.is_empty() =>
            {
                let has_default = matches!(name, "SwitchWithDefault" | "SwitchIntegerWithDefault");
                let is_int = matches!(name, "SwitchInteger" | "SwitchIntegerWithDefault");
                let disc_expr = self.emit_node(args[0], depth + 1)?;
                let mut rest = &args[1..];
                let default_node = if has_default {
                    let last = *rest.last().unwrap();
                    rest = &rest[..rest.len() - 1];
                    Some(last)
                } else {
                    None
                };
                if rest.len() % 2 != 0 {
                    return Ok(format!(
                        "{{ let mut _v = 0.0_f64; if (ctx.eval_node)(ctx, {index}, &mut _v) != 0 {{ return Err(2); }} Ok::<f64, i32>(watch_single(_v)) }}"
                    ));
                }
                let disc_var = self.tmp("sw");
                let label = self.tmp("swl");
                let mut code = format!(
                    "{{ {} let {disc_var} = watch_single(({disc_expr})?); ",
                    Self::eval_tick()
                );
                if is_int {
                    code.push_str(&format!("let {disc_var} = {disc_var}.trunc(); "));
                }
                code.push_str(&format!("'{label}: loop {{ "));
                for pair in rest.chunks_exact(2) {
                    let case_expr = self.emit_node(pair[0], depth + 1)?;
                    let body_expr = self.emit_node(pair[1], depth + 1)?;
                    if is_int {
                        code.push_str(&format!(
                            "if {disc_var} == (watch_single(({case_expr})?)).trunc() {{ break '{label} {body_expr}; }} "
                        ));
                    } else {
                        code.push_str(&format!(
                            "if {disc_var} == watch_single(({case_expr})?) {{ break '{label} {body_expr}; }} "
                        ));
                    }
                }
                if let Some(def) = default_node {
                    let def_expr = self.emit_node(def, depth + 1)?;
                    code.push_str(&format!("break '{label} {def_expr}; }} }}"));
                } else {
                    code.push_str(&format!("break '{label} Ok::<f64, i32>(0.0_f64); }} }}"));
                }
                Ok(code)
            }
            _ => {
                if !is_vm_cut_function(name) && NATIVE_FUNCTION_NAMES.binary_search(&name).is_ok() {
                    if let Ok(used) = used_children(name, &args) {
                        let mut arg_exprs = Vec::with_capacity(used.len());
                        for child in used {
                            let var = self.tmp("a");
                            let expr = self.emit_node(child, depth + 1)?;
                            arg_exprs.push((var, expr));
                        }
                        let var_names: Vec<String> =
                            arg_exprs.iter().map(|(v, _)| v.clone()).collect();
                        if let Ok(pure_expr) = apply_pure_op(name, &var_names) {
                            let mut code = format!("{{ {} ", Self::eval_tick());
                            for (var, expr) in arg_exprs {
                                code.push_str(&format!("let {var} = ({expr})?; "));
                            }
                            code.push_str(&format!("Ok::<f64, i32>(watch_single({pure_expr})) }}"));
                            return Ok(code);
                        }
                    }
                }
                Ok(format!(
                    "{{ let mut _v = 0.0_f64; if (ctx.eval_node)(ctx, {index}, &mut _v) != 0 {{ return Err(2); }} Ok::<f64, i32>(watch_single(_v)) }}"
                ))
            }
        }
    }
}

#[cfg(windows)]
fn compound_op_expr(base_name: &str) -> &'static str {
    match base_name {
        "SetAdd" => "_old + _val",
        "SetSubtract" => "_old - _val",
        "SetMultiply" => "_old * _val",
        "SetDivide" => "_old / _val",
        "SetMod" => "f64::from((((_old as f32) % (_val as f32)) + (_val as f32)) % (_val as f32))",
        "SetRem" => "_old % _val",
        "SetPower" => "_old.powf(_val)",
        _ => unreachable!(),
    }
}

#[cfg(windows)]
/// Identify constant-slot `ENGINE_ROM_BLOCK` (`3000`) `Get` nodes eligible
/// for hoisting out of per-entity batch loops (P7).
/// Returns `(node_index, rom_slot)` pairs in node order.
pub(crate) fn hoist_engine_rom_reads(nodes: &[EngineNode]) -> Vec<(usize, usize)> {
    let mut hoisted = Vec::new();
    for (index, node) in nodes.iter().enumerate() {
        if node.func.as_deref() != Some("Get") || node.args.len() != 2 {
            continue;
        }
        let (Some(block_idx), Some(slot_idx)) = (node.args[0].as_u64(), node.args[1].as_u64())
        else {
            continue;
        };
        let (Some(block_node), Some(slot_node)) =
            (nodes.get(block_idx as usize), nodes.get(slot_idx as usize))
        else {
            continue;
        };
        if !is_numeric(block_node) || !is_numeric(slot_node) {
            continue;
        }
        let block = block_node.value.as_ref().and_then(|v| v.as_f64());
        let slot = slot_node.value.as_ref().and_then(|v| v.as_f64());
        if let (Some(b), Some(s)) = (block, slot) {
            if b == WATCH_ENGINE_ROM_BLOCK as f64 && s.is_finite() && s >= 0.0 && s.fract() == 0.0 {
                hoisted.push((index, s as usize));
            }
        }
    }
    hoisted
}

/// Emit a deterministic batch entry point (`sono_run_batch`) that executes a
/// compiled callback sequentially across an entity slice sharing an archetype,
/// preserving exact per-entity order and stopping cleanly on the first error (P5).
#[cfg(windows)]
pub(crate) fn emit_batch_callback_source(
    nodes: &[EngineNode],
    root: usize,
    item_fn_name: &str,
    batch_fn_name: &str,
) -> Result<String> {
    let mut src = emit_cfg_callback_source(nodes, root, item_fn_name)?;
    src.push_str(&format!(
        "#[no_mangle]\n\
         pub unsafe extern \"C\" fn {batch_fn_name}(ctxs: *mut WatchHostCtx, outs: *mut f64, count: usize) -> i32 {{\n\
         if count == 0 {{ return 0; }}\n\
         if ctxs.is_null() || outs.is_null() {{ return 2; }}\n\
         for idx in 0..count {{\n\
         let status = {item_fn_name}(ctxs.add(idx), outs.add(idx));\n\
         if status != 0 {{ return status; }}\n\
         }}\n\
         0\n}}\n"
    ));
    Ok(src)
}
