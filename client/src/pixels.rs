//! CPU pixel work for the Windows host: drawing the mouse pointer into the picture. Plain
//! functions so they are tested on every platform.

/// Draws a straight-alpha BGRA pointer image (`shape_w` pixels wide) over `region`, a `rw`×`rh`
/// BGRA patch of the screen whose top-left is the shape's pixel (`ox`, `oy`).
pub fn blend_pointer(region: &mut [u8], (rw, rh): (u32, u32), shape: &[u8], shape_w: u32, (ox, oy): (u32, u32)) {
    for y in 0..rh as usize {
        for x in 0..rw as usize {
            let s = ((oy as usize + y) * shape_w as usize + ox as usize + x) * 4;
            let Some(sp) = shape.get(s..s + 4) else { continue };
            let a = sp[3] as u32;
            if a == 0 {
                continue;
            }
            let d = &mut region[(y * rw as usize + x) * 4..][..4];
            for c in 0..3 {
                d[c] = ((sp[c] as u32 * a + d[c] as u32 * (255 - a) + 127) / 255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: usize, h: usize, bgra: [u8; 4]) -> Vec<u8> {
        bgra.iter().copied().cycle().take(w * h * 4).collect()
    }

    #[test]
    fn pointer_blends_with_straight_alpha_from_an_offset() {
        // 2×2 shape: opaque black, transparent, half-white, opaque white.
        let shape = [0, 0, 0, 255, 9, 9, 9, 0, 255, 255, 255, 128, 255, 255, 255, 255];
        // A 1×2 grey patch showing the shape's right column.
        let mut region = solid(1, 2, [100, 100, 100, 255]);
        blend_pointer(&mut region, (1, 2), &shape, 2, (1, 0));
        assert_eq!(region, [100, 100, 100, 255, 255, 255, 255, 255]);
        let mut region = solid(1, 1, [100, 100, 100, 255]);
        blend_pointer(&mut region, (1, 1), &shape, 2, (0, 1));
        assert_eq!(region, [178, 178, 178, 255]);
    }
}
