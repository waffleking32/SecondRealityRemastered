//! The per-face decisions of the polygon pipeline: the combined flags, the
//! cull and the light (`VISU/ADRAW.ASM`).
//!
//! Adapted from the port's `bins/secondreality/src/parts/visu/draw.rs`
//! (`poly_flags`, `cull`, `light`, `normallight`, `face_sides`).

use sr_assets::visu::Face;

use super::math::{Rotated, RotatedNormal, VF_DOWN, VF_FAR, VF_LEFT, VF_NEAR, VF_RIGHT, VF_UP};

/// `F_2SIDE` (`AD.INC:69`).
pub const F_2SIDE: u16 = 0x0200;
/// `F_SHADE8` and `F_SHADE16` (`AD.INC:70-71`); the pipeline reads only
/// their union, `F_SHADE32`.
pub const F_SHADE8: u16 = 0x0400;
pub const F_SHADE16: u16 = 0x0800;
/// `F_SHADE32` (`AD.INC:72`): the bits `calclight` masks.
pub const F_SHADE32: u16 = 0x0C00;
/// `F_GOURAUD` (`AD.INC:73`).
pub const F_GOURAUD: u16 = 0x1000;

/// `newlight` (`ADRAW.ASM:46-72`) in 1.14 units, fixed in camera space.
pub const NEWLIGHT: [i32; 3] = [12118, 10603, 3030];

/// `MAXPOLYSIDES` (`AD.INC:51`): the original's fixed vertex buffers.
pub const MAX_FACE_SIDES: usize = 16;

/// `_draw_polylist`'s `POLYFLAGS` (`ADRAW.ASM:465-471`): `or ax,0f00h` then
/// `and ax,cx`, where `cx` is the face record's sides-and-flags word. The
/// face's high byte is kept, bits 8..11 are forced on, and `F_GOURAUD` /
/// `F_TEXTURE` (bits 12/13) survive only if the object enables them.
pub fn poly_flags(face_flags: u16, object_flags: u16) -> u16 {
    (object_flags | 0x0F00) & face_flags
}

/// `checkculling` and the per-face tests around it (`ADRAW.ASM:74-95`,
/// `:474-493`): true when the face draws nothing.
///
/// `screen_flags` is the AND of the face's projected vertices' `VF_*` flags —
/// `calc_project`'s result for the face, or the object's `o->vf` for the
/// whole object (`VISU.C:111-112`). Any shared bit means every vertex is on
/// the same out-of-window side (or behind the near plane), so no pixel can
/// survive the clips. Pass 0 when the caller has not computed it.
pub fn cull(
    face: &Face,
    object_flags: u16,
    rotated_normals: &[RotatedNormal],
    rotated_vertices: &[Rotated],
    screen_flags: u16,
) -> bool {
    // `cmp word ptr ds:[si+2],-1 ; je @@cull2` (`ADRAW.ASM:475-476`): the
    // whole colour word, reserved byte included, is compared.
    if face.color == -1 {
        return true;
    }
    // Any bit shared by every projected vertex puts the whole face outside
    // one window plane (or behind the near plane), where no clip can leave a
    // pixel. This is `vis_drawobject`'s object-level early out
    // (`VISU.C:111-112`) generalised to the face.
    let all_flags = VF_UP | VF_DOWN | VF_LEFT | VF_RIGHT | VF_NEAR | VF_FAR;
    if screen_flags & all_flags != 0 {
        return true;
    }

    let flags = poly_flags(face.flags, object_flags);
    if flags & F_2SIDE != 0 {
        return false;
    }

    // `checkculling` (`ADRAW.ASM:74-95`): the rotated normal read with
    // `movsx` as a signed word, the rotated vertex as a dword, the three
    // 32x32 products accumulated in `ecx:ebp` (64 bits), then `rcl ecx,1 ;
    // cmc`: hidden when the sign bit is clear, i.e. when the dot is >= 0.
    let normal = rotated_normals
        .get(face.normal as usize)
        .copied()
        .unwrap_or_default();
    let first = face
        .vertices
        .first()
        .and_then(|&index| rotated_vertices.get(index as usize))
        .copied()
        .unwrap_or_default();
    let dot = i64::from(normal.x)
        .wrapping_mul(i64::from(first.x))
        .wrapping_add(i64::from(normal.y).wrapping_mul(i64::from(first.y)))
        .wrapping_add(i64::from(normal.z).wrapping_mul(i64::from(first.z)));
    dot >= 0
}

/// `calclight`/`normallight` (`ADRAW.ASM:20-72`): the shade added to a face's
/// base colour.
///
/// `face_flags` is the combined polygon flags ([`poly_flags`]), because
/// `calclight` reads the shade bits from `POLYFLAGS`. `normal` is the rotated
/// normal (`nlist`, 16-bit components, `UNIT` = 16384 for 1.0): `normallight`
/// reads all three components, so a single word cannot carry the parameter.
pub fn light(normal: &RotatedNormal, face_flags: u16) -> u8 {
    let shade = face_flags & F_SHADE32;
    if shade == 0 {
        // `and ax,F_SHADE32 ; jz @@nc` (`ADRAW.ASM:25-26`) then `xor ax,ax`
        // falls into the 1..=30 clamp, so "no shade" is one, not zero.
        return 1;
    }
    let brightness = normallight(normal);
    // `shr dx,10 ; mov cx,6 ; sub cx,dx ; shr ax,cl` (`:29-34`): the 8-colour
    // band shifts by 5, the 16-colour by 4 and the 32-colour by 3.
    let shift = 6 - (shade >> 10);
    let value = u16::from(brightness) >> shift;
    value.clamp(1, 30) as u8
}

/// `normallight` (`ADRAW.ASM:46-72`): the dot of the rotated normal with
/// [`NEWLIGHT`], taken from the high word and shifted
/// right five more, plus 128, clamped to 0..=255.
fn normallight(normal: &RotatedNormal) -> u8 {
    // Three `imul` products accumulated in 16-bit `bp:cx` (`add`/`adc`); the
    // 32-bit sum is exact for the signed-word inputs, so i32 wrapping is the
    // same bits.
    let dot = i32::from(normal.x)
        .wrapping_mul(NEWLIGHT[0])
        .wrapping_add(i32::from(normal.y).wrapping_mul(NEWLIGHT[1]))
        .wrapping_add(i32::from(normal.z).wrapping_mul(NEWLIGHT[2]));
    // `mov ax,dx ; sar ax,5 ; add ax,128` (`:61-63`).
    let high = (dot >> 16) as i16;
    let value = i32::from(high >> 5) + 128;
    value.clamp(0, 255) as u8
}

/// The vertices `_draw_polylist` copies (`REPT MAXPOLYSIDES`,
/// `ADRAW.ASM:517-532`): a record with more than 16 would overwrite `poly1`'s
/// colour array, so the port takes 16. The shipped maximum is 12 (U2E.039).
pub fn face_sides(face: &Face) -> usize {
    usize::from(face.sides)
        .min(MAX_FACE_SIDES)
        .min(face.vertices.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(vertices: &[u16], flags: u16) -> Face {
        Face {
            sides: vertices.len() as u8,
            flags,
            color: 0x0A,
            normal: 0,
            vertices: vertices.to_vec(),
            offset: 0,
        }
    }

    // ---------------------------------------------------------------------
    // Culling
    // ---------------------------------------------------------------------

    #[test]
    fn cull_rejects_a_colour_minus_one_face() {
        let normals = [RotatedNormal {
            x: 0,
            y: 0,
            z: 16384,
        }];
        let vertices = [Rotated {
            x: 0,
            y: 0,
            z: -1,
            normal: 0,
        }];
        let mut f = face(&[0], 0);
        f.color = -1;
        assert!(cull(&f, 0xF001, &normals, &vertices, 0));
    }

    #[test]
    fn cull_uses_the_sign_of_normal_dot_first_vertex() {
        // A normal (0,0,UNIT) and a first rotated vertex (0,0,-1): the dot
        // is negative, so the face is visible (`checkculling` returns
        // carry=1=visible when the 64-bit sum is negative).
        let normals = [RotatedNormal {
            x: 0,
            y: 0,
            z: 16384,
        }];
        let front = [Rotated {
            x: 0,
            y: 0,
            z: -1,
            normal: 0,
        }];
        let back = [Rotated {
            x: 0,
            y: 0,
            z: 1,
            normal: 0,
        }];
        let f = face(&[0], 0);
        assert!(!cull(&f, 0xF001, &normals, &front, 0));
        assert!(cull(&f, 0xF001, &normals, &back, 0));
    }

    #[test]
    fn cull_keeps_a_two_sided_face_with_a_positive_dot() {
        // `test cs:poly1[POLYFLAGS],F_2SIDE; jnz @@2side` skips the dot test.
        let normals = [RotatedNormal {
            x: 0,
            y: 0,
            z: 16384,
        }];
        let back = [Rotated {
            x: 0,
            y: 0,
            z: 1,
            normal: 0,
        }];
        let f = face(&[0], F_2SIDE);
        assert!(!cull(&f, 0xF001, &normals, &back, 0));
    }

    #[test]
    fn cull_skips_a_face_all_of_whose_vertices_share_an_out_flag() {
        // The caller's AND of the projected flags is nonzero: every vertex
        // is right of the window, so no pixel survives the right clip.
        let normals = [RotatedNormal {
            x: 0,
            y: 0,
            z: 16384,
        }];
        let front = [Rotated {
            x: 0,
            y: 0,
            z: -1,
            normal: 0,
        }];
        let f = face(&[0], 0);
        assert!(cull(&f, 0xF001, &normals, &front, VF_RIGHT));
        assert!(!cull(&f, 0xF001, &normals, &front, 0));
    }

    #[test]
    fn poly_flags_forces_the_face_byte_and_gates_gouraud_on_the_object() {
        // `or ax,0f00h ; and ax,cx`: F_2SIDE, the shade bands and F_FLIP are
        // always taken from the face; F_GOURAUD only when the object enables
        // it (F_DEFAULT 0xF001 has bit 12 set).
        assert_eq!(poly_flags(0x1C00, 0xF001), 0x1C00);
        assert_eq!(poly_flags(0x1C00, 0x0001), 0x0C00);
        assert_eq!(poly_flags(0x0200, 0x0001), 0x0200);
        assert_eq!(poly_flags(0x0100, 0x0000), 0x0100);
    }

    // ---------------------------------------------------------------------
    // Lighting
    // ---------------------------------------------------------------------

    #[test]
    fn light_of_the_eight_principal_normals() {
        // normallight = clamp(((dot >> 16) as i16 >> 5) + 128, 0, 255), then
        // calclight shifts by 6 - (flags >> 10) and clamps 1..=30. The light
        // vector is (12118, 10603, 3030) and UNIT is 16384. With the 32-shade
        // band (shift 3): the six axes are +x 27, -x 4, +y 26, -y 5, +z 18,
        // -z 13, and the eight cube corners follow.
        let principal = [
            (
                RotatedNormal {
                    x: 16384,
                    y: 0,
                    z: 0,
                },
                27,
            ),
            (
                RotatedNormal {
                    x: -16384,
                    y: 0,
                    z: 0,
                },
                4,
            ),
            (
                RotatedNormal {
                    x: 0,
                    y: 16384,
                    z: 0,
                },
                26,
            ),
            (
                RotatedNormal {
                    x: 0,
                    y: -16384,
                    z: 0,
                },
                5,
            ),
            (
                RotatedNormal {
                    x: 0,
                    y: 0,
                    z: 16384,
                },
                18,
            ),
            (
                RotatedNormal {
                    x: 0,
                    y: 0,
                    z: -16384,
                },
                13,
            ),
        ];
        for (normal, expected) in principal {
            assert_eq!(light(&normal, F_SHADE32), expected, "{normal:?}");
        }

        // The eight cube corners: +++ 30, ++- 30, +-+ 20, +-- 14, -++ 17,
        // -+- 11, --+ 1, --- 1.
        let corners = [
            (1, 1, 1, 30),
            (1, 1, -1, 30),
            (1, -1, 1, 20),
            (1, -1, -1, 14),
            (-1, 1, 1, 17),
            (-1, 1, -1, 11),
            (-1, -1, 1, 1),
            (-1, -1, -1, 1),
        ];
        for (x, y, z, expected) in corners {
            let normal = RotatedNormal {
                x: x * 16384,
                y: y * 16384,
                z: z * 16384,
            };
            assert_eq!(light(&normal, F_SHADE32), expected, "{normal:?}");
        }
    }

    #[test]
    fn light_sweeps_the_three_shade_bands() {
        // `shr ax,cl` with cl = 6 - (flags >> 10): the 8-colour band shifts
        // by 5, the 16-colour by 4 and the 32-colour by 3. +x's brightness is
        // 222: 222>>5 = 6, 222>>4 = 13, 222>>3 = 27.
        let n = RotatedNormal {
            x: 16384,
            y: 0,
            z: 0,
        };
        assert_eq!(light(&n, F_SHADE8), 6);
        assert_eq!(light(&n, F_SHADE16), 13);
        assert_eq!(light(&n, F_SHADE32), 27);
        // No shade bit: `xor ax,ax` then the 1..=30 clamp gives 1.
        assert_eq!(light(&n, 0), 1);
        assert_eq!(light(&n, F_2SIDE), 1);
    }

    #[test]
    fn light_clamps_at_one_and_thirty() {
        // A normal opposite every light component: normallight is 0, so the
        // shifted value is 0 and the low clamp returns 1.
        let dark = RotatedNormal {
            x: -16384,
            y: -16384,
            z: -16384,
        };
        assert_eq!(light(&dark, F_SHADE32), 1);
        // The light vector itself: dot = 268,450,433, high word 4096,
        // normallight = 256 -> 255; 255>>3 = 31 -> the high clamp returns 30.
        let lit = RotatedNormal {
            x: 12118,
            y: 10603,
            z: 3030,
        };
        assert_eq!(light(&lit, F_SHADE32), 30);
    }
}
