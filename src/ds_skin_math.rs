//! Opt-in native math with per-function calibration, periodic shadow and native fallback.
//! No screenshots, GL calls or guest state workers.
use crate::{
    abi::GuestFunction,
    cpu::Cpu,
    mem::{ConstVoidPtr, MutPtr},
    Environment,
};
use std::time::{Duration, Instant};

#[path = "ds_skin_math_bounds.rs"]
mod bounds;
use bounds::{overlap, span};
#[path = "ds_skin_math_policy.rs"]
mod policy;
use policy::{Action, Mode};
#[path = "ds_skin_vectors.rs"]
mod strided;

const ENTRIES: [u32; 2] = [0x0037_f814, 0x0037_fac8];
const BKPT: u32 = 0xe120_0070;
const PUSH: u32 = 0xe92d_40f0;
const FP_FLAGS: u32 = 0x9f;
const MAX_VERTICES: u32 = 32_768;

#[derive(Default)]
pub(crate) struct State {
    armed: bool,
    output: Vec<u8>,
    host_since_check: [u16; 2],
    mode: Mode,
    disabled: bool,
    force_every: u64,
    accelerated: [u64; 2],
    native_calls: [u64; 2],
    forced_fallback: [u64; 2],
    capture_ns: [u128; 2],
    handler_ns: [u128; 2],
    calls: [u64; 2],
    vertices: [u64; 2],
    compared: [u64; 2],
    mismatches: [u64; 2],
    unsupported: [u64; 2],
    original_ns: [u128; 2],
    kernel_ns: [u128; 2],
    last_report: Option<Instant>,
}

fn bytes(env: &Environment, at: u32, len: usize) -> Option<&[u8]> {
    if at < 0x1000 || len == 0 || u64::from(at).checked_add(len as u64)? > 1u64 << 32 {
        return None;
    }
    let slice = env
        .mem
        .get_bytes_fallible(ConstVoidPtr::from_bits(at), len.try_into().ok()?)?;
    (slice.len() == len).then_some(slice)
}
fn word(env: &Environment, at: u32) -> Option<u32> {
    Some(u32::from_le_bytes(bytes(env, at, 4)?.try_into().ok()?))
}
fn fingerprint(env: &Environment, at: u32, len: usize) -> Option<u64> {
    Some(
        bytes(env, at, len)?
            .iter()
            .fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
                (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3)
            }),
    )
}
pub(crate) fn prime(env: &mut Environment) {
    let requested = std::env::var("TOUCHHLE_DS_SKIN_MATH").ok();
    let mode = Mode::parse(requested.as_deref());
    if !cfg!(any(
        target_arch = "aarch64",
        all(target_arch = "x86_64", target_os = "linux")
    )) || mode == Mode::Off
    {
        return;
    }
    let known = env.bundle.bundle_identifier() == "com.ea.deadspace.bv"
        && fingerprint(env, ENTRIES[0], 692) == Some(55_936_553_603_488_786)
        && fingerprint(env, ENTRIES[1], 716) == Some(10_538_268_167_844_965_500)
        && fingerprint(env, 0x0053_d1a4, 16) == Some(5_222_870_166_602_214_087)
        && ENTRIES.iter().all(|at| word(env, *at) == Some(PUSH));
    if !known {
        echo!("[DSskin] unknown original skin/GetData instructions; shadow not armed");
        return;
    }
    for at in ENTRIES {
        env.mem.write(MutPtr::<u32>::from_bits(at), BKPT);
        env.cpu.invalidate_cache_range(at, 4);
    }
    env.framework_state.opengles.ds_skin_math.armed = true;
    env.framework_state.opengles.ds_skin_math.mode = mode;
    env.framework_state.opengles.ds_skin_math.force_every =
        std::env::var("TOUCHHLE_DS_SKIN_MATH_FORCE_FALLBACK_EVERY")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);

    echo!("[DSskin] armed mode={:?};64 native output/FP matches required per function, periodic shadow256; mismatch disables host for process; original timings include bridge/scheduling",mode);
}

struct Array {
    at: u32,
    stride: usize,
}
fn array(
    env: &Environment,
    global: u32,
    components: u32,
    size: usize,
    max_stride: usize,
) -> Result<Array, &'static str> {
    let obj = word(env, global).ok_or("array-global")?;
    if obj < 0x1000 {
        return Err("invalid-object");
    }
    let actual =
        word(env, obj.checked_add(68).ok_or("object-overflow")?).ok_or("array-components")?;
    let base = word(env, obj.checked_add(76).ok_or("object-overflow")?).ok_or("array-base")?;
    let offset = word(env, obj.checked_add(84).ok_or("object-overflow")?).ok_or("array-offset")?;
    let stride =
        word(env, obj.checked_add(88).ok_or("object-overflow")?).ok_or("array-stride")? as usize;
    if actual != components || stride < size || stride > max_stride || (size > 4 && stride % 4 != 0)
    {
        return Err("unsupported-array-layout");
    }
    Ok(Array {
        at: span(base, u64::from(offset), size)?,
        stride,
    })
}
fn capture_strided(
    env: &Environment,
    args: [u32; 4],
    normal: bool,
) -> Result<(u32, strided::Checked<'_>), &'static str> {
    let [dest, first, count, _] = args;
    if count == 0 || count > MAX_VERTICES || first > 1_048_576 {
        return Err("vertex-range");
    }
    let pos = array(env, 0x00ab_b844, 3, 12, 64)?;
    let idx = array(env, 0x00ab_b848, 4, 4, 16)?;
    let wgt = array(env, 0x00ab_b84c, 4, 16, 64)?;
    // ProcessSkinNormal applies "first" using the component counts,
    // then advances by byte strides. Accept padded inputs only at first=0.
    if !policy::supports_layout(normal, first, [pos.stride, idx.stride, wgt.stride]) {
        return Err("normal-first-with-padding");
    }
    let range = |a: &Array, size: usize| -> Result<(u32, usize), &'static str> {
        let len = (count as usize - 1) * a.stride + size;
        span(a.at, u64::from(first) * a.stride as u64, len).map(|at| (at, len))
    };
    let pr = range(&pos, 12)?;
    let ir = range(&idx, 4)?;
    let wr = range(&wgt, 16)?;
    let destination = (
        span(dest, u64::from(first) * 12, count as usize * 12)?,
        count as usize * 12,
    );
    if [pr, ir, wr].iter().any(|r| overlap(destination, *r)) {
        return Err("aliased-output");
    }
    let positions = bytes(env, pr.0, pr.1).ok_or("positions-unreadable")?;
    let weights = bytes(env, wr.0, wr.1).ok_or("weights-unreadable")?;
    let indices = bytes(env, ir.0, ir.1).ok_or("indices-unreadable")?;
    let input = strided::check(
        count,
        (positions, pos.stride),
        (weights, wgt.stride),
        (indices, idx.stride),
        |matrices| {
            let holder = word(env, 0x00ab_b83c).ok_or("palette-holder")?;
            if holder < 0x1000 {
                return Err("invalid-palette");
            }
            let matrix_base = word(env, holder.checked_add(8).ok_or("palette-overflow")?)
                .ok_or("palette-data")?;
            let mr = (span(matrix_base, 0, matrices * 64)?, matrices * 64);
            if overlap(destination, mr) {
                return Err("aliased-palette");
            }
            bytes(env, mr.0, mr.1).ok_or("palette-unreadable")
        },
    )?;
    bytes(env, destination.0, destination.1).ok_or("destination-unreadable")?;
    Ok((destination.0, input))
}

fn native_original(env: &mut Environment, entry: u32) {
    crate::ds_native_call::original_after_push(env, entry, PUSH);
}
pub(crate) fn handle_breakpoint(env: &mut Environment) -> bool {
    if !env.framework_state.opengles.ds_skin_math.armed {
        return false;
    }
    let Some(kind) = ENTRIES.iter().position(|at| *at == env.cpu.regs()[Cpu::PC]) else {
        return false;
    };
    if env.cpu.cpsr() & (Cpu::CPSR_THUMB | (1 << 9)) != 0 {
        return false;
    }
    let handler_start = Instant::now();
    let args = <[u32; 4]>::try_from(&env.cpu.regs()[..4]).unwrap();
    let before_fp = env.cpu.fpscr();
    let start = Instant::now();

    let state = &mut env.framework_state.opengles.ds_skin_math;
    let forced = state.force_every != 0 && state.calls[kind] % state.force_every == 0;
    let action = policy::choose(
        state.mode,
        state.disabled,
        state.compared[kind],
        state.host_since_check[kind],
        state.calls[kind],
        true,
        state.force_every,
    );
    // Reentrant original calls see their own scratch. No guest reference
    // survives the calculation, including on unsupported inputs.
    let mut output = std::mem::take(&mut state.output);
    let mut kernel_ns = 0;
    let mut capture_ns = 0;
    let candidate = if action == Action::Native {
        Err("native-policy")
    } else {
        let captured = capture_strided(env, args, kind == 0);
        capture_ns = start.elapsed().as_nanos();
        captured.and_then(|(dest, input)| {
            let begin = Instant::now();
            let result = strided::calculate_vectors(&input, &mut output, kind == 0);
            kernel_ns = begin.elapsed().as_nanos();
            result.map(|flags| (dest, flags))
        })
    };
    let mut original_ns = 0;
    let mut equal = None;
    let mut accelerated = false;
    if let (Action::Host, Ok((dest, flags))) = (action, candidate) {
        if let Some(dst) = env
            .mem
            .get_bytes_fallible_mut(ConstVoidPtr::from_bits(dest), output.len() as u32)
        {
            if dst.len() == output.len() {
                dst.copy_from_slice(&output);
                accelerated = true;
            }
        }
        if accelerated {
            env.cpu.set_fpscr(before_fp | (flags & FP_FLAGS));
            let lr = env.cpu.regs()[Cpu::LR];
            env.cpu.branch(GuestFunction::from_addr_with_thumb_bit(lr));
        }
    }
    if !accelerated {
        let start = Instant::now();
        native_original(env, ENTRIES[kind]);
        original_ns = start.elapsed().as_nanos();
        if let (Action::Compare, Ok((dest, flags))) = (action, candidate) {
            let after_fp = env.cpu.fpscr();
            let matched = bytes(env, dest, output.len()) == Some(output.as_slice())
                && after_fp == (before_fp | (flags & FP_FLAGS));
            equal = Some(matched);
            if !matched {
                echo!("[DSskin] SHADOW MISMATCH kind={} first={} count={} fp_before={:#x} original={:#x} kernel={:#x}; host disabled, native output retained",kind,args[1],args[2],before_fp,after_fp,flags);
            }
        }
    }
    let state = &mut env.framework_state.opengles.ds_skin_math;
    state.output = output;
    state.calls[kind] += 1;
    state.vertices[kind] += u64::from(args[2]);
    state.original_ns[kind] += original_ns;
    state.kernel_ns[kind] += kernel_ns;
    state.capture_ns[kind] += capture_ns;
    state.handler_ns[kind] += handler_start.elapsed().as_nanos();
    if accelerated {
        state.accelerated[kind] += 1;
        state.host_since_check[kind] += 1;
    } else {
        state.native_calls[kind] += 1;
    }
    if forced {
        state.forced_fallback[kind] += 1;
    }
    match equal {
        Some(true) => {
            state.compared[kind] += 1;
            state.host_since_check[kind] = 0;
        }
        Some(false) => {
            state.mismatches[kind] += 1;
            state.disabled = true;
        }
        None => {
            if action != Action::Native && (candidate.is_err() || !accelerated) {
                state.unsupported[kind] += 1;
            }
        }
    }
    if state.calls[kind] <= 4 {
        echo!("[DSskin] sample mode={:?} kind={} first={} count={} eligibility={:?} action={:?} equal={:?} native_ns={} kernel_ns={}",state.mode,kind,args[1],args[2],candidate.err(),action,equal,original_ns,kernel_ns);
    }
    let now = Instant::now();
    if state
        .last_report
        .is_none_or(|last| now.duration_since(last) >= Duration::from_secs(2))
    {
        state.last_report = Some(now);
        echo!("[DSskin] mode={:?} calls={:?} vertices={:?} compared={:?} mismatches={:?} unsupported={:?} accelerated={:?} native_calls={:?} forced={:?} disabled={} original_ns={:?} kernel_ns={:?} capture_ns={:?} handler_ns={:?}; hook/observer overhead included",state.mode,state.calls,state.vertices,state.compared,state.mismatches,state.unsupported,state.accelerated,state.native_calls,state.forced_fallback,state.disabled,state.original_ns,state.kernel_ns,state.capture_ns,state.handler_ns);
    }
    true
}
