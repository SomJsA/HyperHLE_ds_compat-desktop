//! Bounded borrowed inputs for the synchronous CPU skin kernel. No guest writes.
#[cfg(test)]
pub(crate) struct Output {
    pub bytes: Vec<u8>,
    pub flags: u32,
}

pub(crate) struct Inputs<'a> {
    pub positions: &'a [u8],
    pub position_stride: usize,
    pub weights: &'a [u8],
    pub weight_stride: usize,
    pub indices: &'a [u8],
    pub index_stride: usize,
    pub matrices: &'a [u8],
    pub count: u32,
}

extern "C" {
    fn touchHLE_ds_skin_vectors_le(
        dst: *mut u8,
        pos: *const u8,
        pos_stride: u32,
        wgt: *const u8,
        wgt_stride: u32,
        idx: *const i8,
        idx_stride: u32,
        mat: *const u8,
        count: u32,
        normal: u32,
    ) -> u32;
}

fn word(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(data[at..at + 4].try_into().unwrap())
}
fn ordinary(bits: u32) -> bool {
    let bits = bits & 0x7fff_ffff;
    (bits == 0) | (bits.wrapping_sub(0x0080_0000) < 0x7f00_0000)
}
fn shape(data: &[u8], stride: usize, components: usize, max: usize, n: usize) -> bool {
    n > 0
        && n <= 32768
        && stride >= components
        && stride <= max
        && (components <= 4 || stride % 4 == 0)
        && data.len() == (n - 1) * stride + components
}

// Needed before borrowing the exact palette span. No float operations, input
// copies or allocation, and no read of inactive bone indices past termination.
fn palette_matrices(
    weights: &[u8],
    weight_stride: usize,
    indices: &[u8],
    index_stride: usize,
    count: u32,
) -> Result<usize, &'static str> {
    let n = count as usize;
    if !shape(weights, weight_stride, 16, 64, n) || !shape(indices, index_stride, 4, 16, n) {
        return Err("strided-weight-index-shape");
    }
    let mut maximum = 0u8;
    for (ws, ids) in weights
        .chunks(weight_stride)
        .zip(indices.chunks(index_stride))
    {
        // shape() guarantees even the final partial stride has four components.
        let ws = &ws[..16];
        let ids = &ids[..4];
        for b in 0..4 {
            let bits = word(ws, b * 4);
            if b != 0 && bits & 0x7000_0000 == 0 {
                break;
            }
            if !ordinary(bits) {
                return Err("strided-weight-index");
            }
            maximum = maximum.max(ids[b]);
        }
    }
    // Guest bone indices are signed. Testing the unsigned maximum catches
    // every negative index before any matrix access.
    if maximum > i8::MAX as u8 {
        return Err("strided-weight-index");
    }
    Ok(usize::from(maximum) + 1)
}

// Validate even on CPUs with flush-to-zero enabled. Ignore interleaved padding.
fn packed_ordinary(data: &[u8]) -> bool {
    data.chunks_exact(4)
        .all(|v| ordinary(u32::from_le_bytes(v.try_into().unwrap())))
}

// Only a checked view can reach the native kernel. Borrow the exact palette
// span from the caller after resolving active indices once.
pub(crate) struct Checked<'a>(Inputs<'a>);

pub(crate) fn check<'a>(
    count: u32,
    (positions, position_stride): (&'a [u8], usize),
    (weights, weight_stride): (&'a [u8], usize),
    (indices, index_stride): (&'a [u8], usize),
    palette: impl FnOnce(usize) -> Result<&'a [u8], &'static str>,
) -> Result<Checked<'a>, &'static str> {
    if !shape(positions, position_stride, 12, 64, count as usize) {
        return Err("strided-shape");
    }
    let needed = palette_matrices(weights, weight_stride, indices, index_stride, count)?;
    let matrices = palette(needed)?;
    if matrices.len() % 64 != 0 || matrices.len() > 128 * 64 {
        return Err("strided-shape");
    }
    if matrices.len() < needed * 64 {
        return Err("strided-palette-index");
    }
    let coords_ok = if position_stride == 12 {
        packed_ordinary(positions)
    } else {
        positions.chunks(position_stride).all(|xyz| {
            let xyz = &xyz[..12];
            ordinary(word(xyz, 0)) & ordinary(word(xyz, 4)) & ordinary(word(xyz, 8))
        })
    };
    if !coords_ok || !packed_ordinary(matrices) {
        return Err("strided-fp-input");
    }
    Ok(Checked(Inputs {
        positions,
        position_stride,
        weights,
        weight_stride,
        indices,
        index_stride,
        matrices,
        count,
    }))
}

#[cfg(test)]
pub(crate) fn calculate(input: &Inputs<'_>) -> Result<Output, &'static str> {
    calculate_test(input, false)
}

#[cfg(test)]
pub(crate) fn calculate_test(input: &Inputs<'_>, normal: bool) -> Result<Output, &'static str> {
    let checked = check(
        input.count,
        (input.positions, input.position_stride),
        (input.weights, input.weight_stride),
        (input.indices, input.index_stride),
        |_| Ok(input.matrices),
    )?;
    let mut bytes = Vec::new();
    let flags = calculate_vectors(&checked, &mut bytes, normal)?;
    Ok(Output { bytes, flags })
}

pub(crate) fn calculate_vectors(
    Checked(input): &Checked<'_>,
    bytes: &mut Vec<u8>,
    normal: bool,
) -> Result<u32, &'static str> {
    // No staging f32 buffer. Each successful call replaces every output byte.
    bytes.resize(input.count as usize * 12, 0);
    // Exact spans, bounded strides, all active indices and float bit patterns
    // validated above. Borrowed inputs remain immutable for this synchronous call.
    let flags = unsafe {
        touchHLE_ds_skin_vectors_le(
            bytes.as_mut_ptr(),
            input.positions.as_ptr(),
            input.position_stride as u32,
            input.weights.as_ptr(),
            input.weight_stride as u32,
            input.indices.as_ptr().cast(),
            input.index_stride as u32,
            input.matrices.as_ptr(),
            input.count,
            u32::from(normal),
        )
    };
    if flags & 0x8000_0000 != 0 {
        return Err("fp-exception-native-required");
    }
    Ok(flags)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input<'a>(
        pos: &'a [u8],
        weights: &'a [u8],
        indices: &'a [u8],
        matrices: &'a [u8],
    ) -> Inputs<'a> {
        Inputs {
            positions: pos,
            position_stride: 12,
            weights,
            weight_stride: 16,
            indices,
            index_stride: 4,
            matrices,
            count: 1,
        }
    }

    #[test]
    fn strided_shapes_indices_specials_and_inactive_padding_are_bounded() {
        let pos = [1.0f32, -2.0, 3.0]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect::<Vec<_>>();
        let mut weights = [1.0f32, 0.0, f32::NAN, f32::NAN]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect::<Vec<_>>();
        let mut indices = [0u8, 255, 255, 255];
        let mut matrix = vec![0u8; 64];
        for i in 0..4 {
            matrix[i * 20..i * 20 + 4].copy_from_slice(&1.0f32.to_le_bytes());
        }
        let output = calculate(&input(&pos, &weights, &indices, &matrix)).unwrap();
        assert_eq!(output.bytes, pos);
        assert_eq!(output.flags, 0);
        assert!(calculate(&Inputs {
            positions: &pos[..11],
            ..input(&pos, &weights, &indices, &matrix)
        })
        .is_err());
        assert!(calculate(&Inputs {
            position_stride: usize::MAX,
            ..input(&pos, &weights, &indices, &matrix)
        })
        .is_err());
        assert!(calculate(&Inputs {
            count: 0,
            ..input(&pos, &weights, &indices, &matrix)
        })
        .is_err());
        assert!(calculate(&Inputs {
            count: 32769,
            ..input(&pos, &weights, &indices, &matrix)
        })
        .is_err());
        assert!(calculate(&Inputs {
            weights: &weights[..15],
            ..input(&pos, &weights, &indices, &matrix)
        })
        .is_err());
        assert!(calculate(&Inputs {
            indices: &indices[..3],
            ..input(&pos, &weights, &indices, &matrix)
        })
        .is_err());
        assert!(calculate(&Inputs {
            matrices: &matrix[..63],
            ..input(&pos, &weights, &indices, &matrix)
        })
        .is_err());
        indices[0] = 1;
        assert!(calculate(&input(&pos, &weights, &indices, &matrix)).is_err());
        indices[0] = 255;
        assert!(palette_matrices(&weights, 16, &indices, 4, 1).is_err());
        indices[0] = 0;
        weights[..4].copy_from_slice(&f32::from_bits(1).to_le_bytes());
        assert!(calculate(&input(&pos, &weights, &indices, &matrix)).is_err());
        weights[..4].copy_from_slice(&1.0f32.to_le_bytes());
        matrix[..4].copy_from_slice(&f32::INFINITY.to_le_bytes());
        assert!(calculate(&input(&pos, &weights, &indices, &matrix)).is_err());
    }

    #[test]
    fn normals_omit_translation_for_every_active_weight() {
        fn pack(x: &[f32]) -> Vec<u8> {
            x.iter().flat_map(|w| w.to_le_bytes()).collect()
        }
        let xyz = pack(&[2.0, 4.0, -8.0]);
        let weights = pack(&[0.75, 0.25, 0.0, 0.0]);
        let mut matrices = [0.0f32; 32];
        for k in [0, 5, 10] {
            matrices[k] = 1.0;
            matrices[k + 16] = -1.0;
        }
        matrices[12] = 4.0;
        matrices[29] = 8.0;
        let mat = pack(&matrices);
        let data = input(&xyz, &weights, &[0, 1, 255, 255], &mat);
        assert_eq!(calculate(&data).unwrap().bytes, pack(&[4.0, 4.0, -4.0]));
        let result = calculate_test(&data, true).unwrap();
        assert_eq!(result.bytes, pack(&[1.0, 2.0, -4.0]));
        assert_eq!(result.flags, 0);
    }

    #[test]
    fn unaligned_byte_views_padding_and_multiple_strides_match_packed() {
        let n = 17;
        let pos = (0..n * 3)
            .map(|i| (i as f32 - 21.0) / 13.0)
            .collect::<Vec<_>>();
        let weights = (0..n)
            .flat_map(|_| [0.75f32, 0.25, 0.0, f32::NAN])
            .collect::<Vec<_>>();
        let indices = (0..n).flat_map(|_| [0i8, 1, -1, -1]).collect::<Vec<_>>();
        let matrices = (0..32)
            .map(|i| {
                if i % 5 == 0 {
                    1.0
                } else {
                    (i as f32 - 12.0) / 17.0
                }
            })
            .collect::<Vec<_>>();
        fn floats(values: &[f32], components: usize, stride: usize) -> Vec<u8> {
            let mut raw = vec![0xff; 1 + (values.len() / components - 1) * stride + components * 4];
            for (i, row) in values.chunks_exact(components).enumerate() {
                for (c, v) in row.iter().enumerate() {
                    raw[1 + i * stride + c * 4..1 + i * stride + c * 4 + 4]
                        .copy_from_slice(&v.to_le_bytes());
                }
            }
            raw
        }
        let p0 = floats(&pos, 3, 12);
        let w0 = floats(&weights, 4, 16);
        let m0 = floats(&matrices, 16, 64);
        let indices0: Vec<u8> = indices.iter().map(|&v| v as u8).collect();
        let mut packed = input(&p0[1..], &w0[1..], &indices0, &m0[1..]);
        packed.count = n as u32;
        let expected = calculate(&packed).unwrap();
        for (ps, ws, is) in [(12, 16, 4), (24, 20, 7), (64, 64, 16)] {
            let p = floats(&pos, 3, ps);
            let w = floats(&weights, 4, ws);
            let m = floats(&matrices, 16, 64);
            let mut idx = vec![0xee; 1 + (n - 1) * is + 4];
            for i in 0..n {
                for b in 0..4 {
                    idx[1 + i * is + b] = indices[i * 4 + b] as u8;
                }
            }
            let result = calculate(&Inputs {
                positions: &p[1..],
                position_stride: ps,
                weights: &w[1..],
                weight_stride: ws,
                indices: &idx[1..],
                index_stride: is,
                matrices: &m[1..],
                count: n as u32,
            })
            .unwrap();
            assert_eq!(result.bytes, expected.bytes);
            assert_eq!(result.flags, expected.flags);
            assert_eq!(p[0], 0xff);
            assert_eq!(w[0], 0xff);
            assert_eq!(m[0], 0xff);
            assert_eq!(idx[0], 0xee);
        }
    }

    #[test]
    fn packed_integer_check_matches_scalar_for_unaligned_vectors_and_tails() {
        let patterns = [
            0u32,
            0x8000_0000,
            1,
            0x007f_ffff,
            0x0080_0000,
            0x7f7f_ffff,
            0x7f80_0000,
            0x7f80_0001,
            0x7fc0_0000,
            0x8000_0001,
            0x807f_ffff,
            0x8080_0000,
            0xff7f_ffff,
            0xff80_0000,
            0xffc0_1234,
        ];
        for width in 1..=17 {
            let mut buf = vec![0xff; 1 + width * 4];
            let data = &mut buf[1..];
            data.fill(0);
            for i in 0..width {
                for bits in patterns {
                    data[i * 4..i * 4 + 4].copy_from_slice(&bits.to_le_bytes());
                    let v = f32::from_bits(bits);
                    let expected = v.is_normal() || bits & 0x7fff_ffff == 0;
                    assert_eq!(ordinary(bits), expected);
                    assert_eq!(packed_ordinary(data), expected, "lane {i}/{width} {bits:x}");
                }
                data[i * 4..i * 4 + 4].fill(0);
            }
        }
    }

    #[test]
    fn strided_padding_is_ignored_and_invalid_active_indices_never_borrow_a_palette() {
        let mut pos = [0u8; 28];
        pos[12..16].fill(0xff);
        let mut weights = [0u8; 36];
        for i in [0, 20] {
            weights[i..i + 4].copy_from_slice(&1.0_f32.to_le_bytes());
        }
        weights[16..20].fill(0xff);
        let mut indices = [255; 9];
        indices[0] = 0;
        indices[5] = 127;
        let palette = [0u8; 128 * 64];
        let checked = check(2, (&pos, 16), (&weights, 20), (&indices, 5), |n| {
            assert_eq!(n, 128);
            Ok(&palette)
        })
        .unwrap();
        let mut bytes = vec![0xab; 1024];
        let result = calculate_vectors(&checked, &mut bytes, true).unwrap();
        assert_eq!(result, 0);
        assert_eq!(bytes, &[0; 24]);
        indices[5] = 128;
        assert!(
            check(2, (&pos, 16), (&weights, 20), (&indices, 5), |_| panic!(
                "invalid signed index"
            ))
            .is_err()
        );
        indices[5] = 0;
        weights[24..28].copy_from_slice(&0.25_f32.to_le_bytes());
        assert!(
            check(2, (&pos, 16), (&weights, 20), (&indices, 5), |_| panic!(
                "invalid second influence"
            ))
            .is_err()
        );
        weights[24..28].fill(0);
        pos[24..28].copy_from_slice(&f32::INFINITY.to_le_bytes());
        assert!(check(2, (&pos, 16), (&weights, 20), (&indices, 5), |_| Ok(
            &palette
        ))
        .is_err());
    }

    // Binary fractions keep every operation exact. Use an independent scalar
    // implementation to check all lanes, weight counts and irregular strides.
    #[test]
    fn vectors_match_scalar_for_each_influence_count_and_layout() {
        fn store(v: &mut [u8], at: usize, x: f32) {
            v[at..at + 4].copy_from_slice(&x.to_le_bytes());
        }
        let mut matrices = vec![0; 8 * 64];
        let matrix = |bone: usize, col: usize, lane: usize| {
            (((bone * 19 + col * 5 + lane * 13) % 31) as f32 - 15.0) * 0.125
        };
        for b in 0..8 {
            for c in 0..4 {
                for j in 0..4 {
                    store(&mut matrices, b * 64 + c * 16 + j * 4, matrix(b, c, j));
                }
            }
        }
        for (ps, ws, is) in [(12, 16, 4), (16, 24, 5), (64, 64, 16)] {
            for n in [1usize, 3, 64, 257] {
                for active in 1..=4 {
                    for normal in [true, false] {
                        let mut p = vec![0xff; (n - 1) * ps + 13];
                        let mut w = vec![0xff; (n - 1) * ws + 17];
                        let mut ids = vec![0xff; (n - 1) * is + 5];
                        let mut expected = Vec::with_capacity(n * 12);
                        for i in 0..n {
                            let xyz = [(i % 9) as f32 - 4.0, 0.25 * ((i % 11) as f32 - 5.0), -2.0];
                            for j in 0..3 {
                                store(&mut p, 1 + i * ps + 4 * j, xyz[j]);
                            }
                            let mut result = [0.0f32; 3];
                            for b in 0..active {
                                let bone = (i + 3 * b) % 8;
                                let factor = (b + 1) as f32 * 0.125;
                                ids[1 + i * is + b] = bone as u8;
                                store(&mut w, 1 + i * ws + 4 * b, factor);
                                for j in 0..3 {
                                    let m = |c| matrix(bone, c, j);
                                    let mut v = xyz[0] * m(0) + xyz[1] * m(1) + xyz[2] * m(2);
                                    if !normal {
                                        v += m(3);
                                    }
                                    result[j] = if b == 0 {
                                        v * factor
                                    } else {
                                        result[j] + v * factor
                                    };
                                }
                            }
                            if active < 4 {
                                store(&mut w, 1 + i * ws + 4 * active, 0.0);
                            }
                            for x in result {
                                expected.extend_from_slice(&x.to_le_bytes());
                            }
                        }
                        let input = Inputs {
                            positions: &p[1..],
                            position_stride: ps,
                            weights: &w[1..],
                            weight_stride: ws,
                            indices: &ids[1..],
                            index_stride: is,
                            matrices: &matrices,
                            count: n as u32,
                        };
                        let out = calculate_test(&input, normal).unwrap();
                        assert_eq!(out.flags, 0);
                        assert_eq!(
                            out.bytes, expected,
                            "n={n}, stride={ps}, active={active}, normal={normal}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn exceptional_output_requires_the_original_and_does_not_poison_the_next_call() {
        let mut pos = [0; 12];
        pos[..4].copy_from_slice(&f32::MAX.to_le_bytes());
        let mut weights = [0; 16];
        weights[..4].copy_from_slice(&1.0f32.to_le_bytes());
        let mut palette = [0; 64];
        palette[..4].copy_from_slice(&2.0f32.to_le_bytes());
        let check_value = |pos: &[u8]| {
            calculate(&Inputs {
                positions: pos,
                position_stride: 12,
                weights: &weights,
                weight_stride: 16,
                indices: &[0; 4],
                index_stride: 4,
                matrices: &palette,
                count: 1,
            })
        };
        assert!(matches!(
            check_value(&pos),
            Err("fp-exception-native-required")
        ));
        assert_eq!(check_value(&[0; 12]).unwrap().flags, 0);
    }

    #[test]
    fn inexact_is_sticky_guest_state_not_a_fallback_condition() {
        let mut pos = [0; 12];
        pos[..4].copy_from_slice(&1.1f32.to_le_bytes());
        let mut weights = [0; 16];
        weights[..4].copy_from_slice(&1.0f32.to_le_bytes());
        let mut palette = [0; 64];
        palette[..4].copy_from_slice(&1.1f32.to_le_bytes());
        let out = calculate(&Inputs {
            positions: &pos,
            position_stride: 12,
            weights: &weights,
            weight_stride: 16,
            indices: &[0; 4],
            index_stride: 4,
            matrices: &palette,
            count: 1,
        })
        .unwrap();
        assert_eq!(out.flags, 1 << 4);
        assert_eq!(&out.bytes[..4], &(1.1f32 * 1.1f32).to_le_bytes());
    }
}
