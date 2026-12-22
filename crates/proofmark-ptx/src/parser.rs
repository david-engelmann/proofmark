#![forbid(unsafe_code)]

use crate::PtxError;
use crate::ast::{PtxModule, RawInst, SharedDecl};

/// Zero-copy PTX ISA 8.x parser supporting both Triton compiled.asm["ptx"]
/// and nvcc --ptx CUDA dumps without allocating per-instruction strings.
pub fn parse_ptx(src: &str) -> Result<PtxModule<'_>, PtxError> {
    let mut version = "8.0";
    let mut target = "sm_90a";
    let mut address_size = 64_u32;
    let mut entry_name = "kernel";
    let mut shared_decls = Vec::new();
    let mut params = Vec::new();
    let mut annotations = Vec::new();
    let mut insts = Vec::new();
    let mut loop_headers = Vec::new();
    let mut ssa_defs = 0_usize;
    let mut in_entry = false;

    for (idx, raw_line) in src.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }

        if let Some(comment) = trimmed.strip_prefix("//") {
            let c = comment.trim();
            if let Some(rest) = c.strip_prefix("@proofmark ")
                && let Some((k, v)) = rest.split_once('=')
            {
                annotations.push((k.trim(), v.trim()));
            }
            continue;
        }

        let code = match trimmed.split_once("//") {
            Some((before, _)) => before.trim(),
            None => trimmed,
        };
        if code.is_empty() {
            continue;
        }

        if let Some(rest) = code.strip_prefix(".version ") {
            version = rest.trim().trim_end_matches(';');
            continue;
        }
        if let Some(rest) = code.strip_prefix(".target ") {
            target = rest.trim().split(',').next().unwrap_or("sm_90a").trim();
            continue;
        }
        if let Some(rest) = code.strip_prefix(".address_size ") {
            address_size = rest.trim().parse::<u32>().unwrap_or(64);
            continue;
        }
        if code.contains(".entry ") {
            in_entry = true;
            if let Some(after) = code.split(".entry ").nth(1) {
                let name = after
                    .split(['(', ' ', '{'])
                    .next()
                    .unwrap_or("kernel")
                    .trim();
                if !name.is_empty() {
                    entry_name = name;
                }
            }
            continue;
        }
        if code.starts_with(".param ") {
            let p = code.trim_end_matches([',', ';']).trim();
            params.push(p);
            continue;
        }
        if code.starts_with(".shared ") {
            if let Some(decl) = parse_shared_decl(code) {
                shared_decls.push(decl);
            }
            continue;
        }
        if code.starts_with(".reg ")
            || code.starts_with(".loc ")
            || code.starts_with(".pragma ")
            || code.starts_with(".maxntid")
            || code == "{"
            || code == "}"
            || code == "("
            || code == ")"
            || code == ");"
        {
            continue;
        }

        if let Some(label) = code.strip_suffix(':')
            && !label.contains(' ')
        {
            loop_headers.push(label);
            continue;
        }

        if !in_entry && !code.ends_with(';') {
            continue;
        }

        let stmt = code.trim_end_matches(';').trim();
        if stmt.is_empty() {
            continue;
        }

        let (predicate, negated_pred, rest) = if let Some(after_at) = stmt.strip_prefix('@') {
            let (neg, p_start) = if let Some(n) = after_at.strip_prefix('!') {
                (true, n)
            } else {
                (false, after_at)
            };
            match p_start.split_once(char::is_whitespace) {
                Some((pred, tail)) => (Some(pred.trim()), neg, tail.trim()),
                None => continue,
            }
        } else {
            (None, false, stmt)
        };

        let (opcode, operands) = match rest.split_once(char::is_whitespace) {
            Some((op, args)) => (op.trim(), args.trim()),
            None => (rest, ""),
        };

        if opcode.starts_with('.') {
            continue;
        }
        if operands.starts_with('%') || operands.starts_with('{') {
            ssa_defs += 1;
        }

        insts.push(RawInst {
            line: line_no,
            predicate,
            negated_pred,
            opcode,
            operands,
        });
    }

    if insts.is_empty() {
        return Err(PtxError::EmptyModule);
    }

    Ok(PtxModule {
        version,
        target,
        address_size,
        entry_name,
        shared_decls,
        params,
        annotations,
        insts,
        loop_headers,
        ssa_defs,
    })
}

fn parse_shared_decl(line: &str) -> Option<SharedDecl<'_>> {
    let cleaned = line.trim_end_matches(';');
    let mut align = 16_usize;
    if let Some(after_align) = cleaned.split(".align ").nth(1) {
        align = after_align
            .split_whitespace()
            .next()
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(16);
    }
    let last_token = cleaned.split_whitespace().last()?;
    if let Some((name, rest)) = last_token.split_once('[') {
        let count_str = rest.strip_suffix(']')?;
        let count = count_str.parse::<usize>().ok()?;
        let elem_bytes = if cleaned.contains(".b8") || cleaned.contains(".u8") {
            1
        } else if cleaned.contains(".f16") || cleaned.contains(".b16") {
            2
        } else if cleaned.contains(".f64") || cleaned.contains(".b64") || cleaned.contains(".u64") {
            8
        } else {
            4
        };
        return Some(SharedDecl {
            name,
            bytes: count.saturating_mul(elem_bytes),
            align,
        });
    }
    None
}
