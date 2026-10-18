//! Happy TAP (Happy Japan multi-needle machines).
//!
//! A TAP file is the stitch-record part of a DST file without the 512-byte header: 3-byte
//! records (balanced ternary, ±12.1 mm per axis, jump and colour-change bits, Y up) ending with
//! `00 00 F3`. Everything about the records — reading (a run of 3+ jumps is a trim) and writing
//! (trims as cancelling jumps in `TrimMode::Command`) — is shared with [`crate::dst`]. TAP stores
//! no name, extents or colours. See `docs/formats/tap.md`.

use crate::WriteOptions;
use crate::common::{ReadCtx, check_input_size, parse_err, prepare};
use crate::dst;
use kasnak_core::{MachineProfile, Result, StitchPattern};

/// Read a TAP file.
pub(crate) fn read(bytes: &[u8], ctx: &mut ReadCtx) -> Result<StitchPattern> {
    check_input_size(bytes)?;
    if bytes.len() < 3 {
        return Err(parse_err("TAP file has no stitch records"));
    }
    dst::read_body(bytes, 0, String::new(), ctx)
}

/// Write a TAP file (DST records, no header).
pub(crate) fn write(
    pattern: &StitchPattern,
    machine: &MachineProfile,
    _opts: &WriteOptions,
) -> Result<Vec<u8>> {
    let prep = prepare(pattern, machine, &dst::SPEC)?;
    Ok(dst::encode_body(&prep).0)
}

/// Content check (TAP has no magic): DST records only, ending with the end marker.
pub(crate) fn sniff(bytes: &[u8]) -> bool {
    dst::looks_like_records(bytes)
}
