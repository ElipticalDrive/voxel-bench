//! The correctly rounded quotient of two f32 values, the same words in Rust and WGSL. In Rust `a / b` is correctly rounded (to the
//! nearest, ties to even); WGSL's own division may be 2.5 units in the last place off, so
//! [`divide_wgsl!`] divides the significands by integer long division instead, which no
//! compiler rearranges: each finite nonzero value is its 24-bit significand m times 2^(e-150)
//! (a subnormal's significand shifted up to 24 bits, its exponent down by as much); the
//! larger significand put over the smaller times 1 or 2 gives a quotient in [1, 2); 25 bits
//! of it by restoring division (the remainder stays below twice the divisor, under 2^25), the
//! last the bit below the result's, the remainder whether anything lies further below; the
//! result's significand cut where its exponent puts it (one place for a normal result, more
//! for a subnormal one, at most 26) and rounded to the nearest, ties to even. Its exponent and
//! significand added as bits carry a significand rounded up to 2^24 into the exponent; past
//! the largest finite value it is infinite. Its domain: `a` finite, `b` finite and not 0 (0 or
//! an infinite or not-a-number value is outside it, as in [`super::mean`]); 0 over anything
//! is 0 of the quotient's sign.

/// `a / b` correctly rounded, by the arithmetic of [`divide_wgsl!`] (what Rust's `a / b`
/// gives over the domain; for the tests that hold the two equal).
pub fn divide(a: f32, b: f32) -> f32 {
    let sign = (a.to_bits() ^ b.to_bits()) & 0x8000_0000;
    if a == 0.0 {
        return f32::from_bits(sign);
    }
    let (mut ma, mut ea) = unpacked(a.to_bits());
    let (mb, eb) = unpacked(b.to_bits());
    if ma < mb {
        ma <<= 1;
        ea -= 1;
    }
    let (mut q, mut r) = (0_u32, ma);
    for _ in 0..25 {
        q <<= 1;
        if r >= mb {
            r -= mb;
            q |= 1;
        }
        r <<= 1;
    }
    let e = ea - eb + 127;
    let s = if e >= 1 { 1 } else { (2 - e).min(26) } as u32;
    let mut m = q >> s;
    let below = (q >> (s - 1)) & 1;
    let rest = (q & ((1 << (s - 1)) - 1)) != 0 || r != 0;
    if below == 1 && (rest || m & 1 == 1) {
        m += 1;
    }
    let bits = ((e.max(1) - 1) as u32) * (1 << 23) + m;
    f32::from_bits(sign | bits.min(0x7f80_0000))
}

/// A finite nonzero value's significand, shifted up to 24 bits, and its exponent.
fn unpacked(bits: u32) -> (u32, i32) {
    let e = ((bits >> 23) & 0xff) as i32;
    let m = bits & 0x7f_ffff;
    if e > 0 {
        return (m | 0x80_0000, e);
    }
    let shift = m.leading_zeros() as i32 - 8;
    (m << shift, 1 - shift)
}

/// The WGSL of [`divide`]: `fn $self.divide(a: f32, b: f32) -> f32`, statement for statement
/// the Rust.
macro_rules! divide_wgsl {
    () => {
        "fn $self.unpacked(bits: u32) -> vec2<i32> {
    let e = i32((bits >> 23u) & 0xffu);
    let m = bits & 0x7fffffu;
    if e > 0 {
        return vec2<i32>(i32(m | 0x800000u), e);
    }
    let shift = i32(countLeadingZeros(m)) - 8;
    return vec2<i32>(i32(m << u32(shift)), 1 - shift);
}

fn $self.divide(a: f32, b: f32) -> f32 {
    let sign = (bitcast<u32>(a) ^ bitcast<u32>(b)) & 0x80000000u;
    if a == 0.0 {
        return bitcast<f32>(sign);
    }
    let pa = $self.unpacked(bitcast<u32>(a));
    let pb = $self.unpacked(bitcast<u32>(b));
    var ma = u32(pa.x);
    var ea = pa.y;
    let mb = u32(pb.x);
    if ma < mb {
        ma = ma << 1u;
        ea -= 1;
    }
    var q = 0u;
    var r = ma;
    for (var i = 0; i < 25; i++) {
        q = q << 1u;
        if r >= mb {
            r -= mb;
            q = q | 1u;
        }
        r = r << 1u;
    }
    let e = ea - pb.y + 127;
    var s = 1u;
    if e < 1 {
        s = u32(min(2 - e, 26));
    }
    var m = q >> s;
    let below = (q >> (s - 1u)) & 1u;
    let rest = (q & ((1u << (s - 1u)) - 1u)) != 0u || r != 0u;
    if below == 1u && (rest || (m & 1u) == 1u) {
        m += 1u;
    }
    let bits = u32(max(e, 1) - 1) * 0x800000u + m;
    return bitcast<f32>(sign | min(bits, 0x7f800000u));
}
"
    };
}
pub(crate) use divide_wgsl;

#[cfg(test)]
mod tests {
    use super::divide;

    /// Over a million pairs of bit patterns (normal, subnormal, either sign, results past the
    /// largest value and below the least), bit for bit Rust's correctly rounded `a / b`.
    #[test]
    fn is_the_correctly_rounded_quotient() {
        let mut s = 0x2545_f491_u32;
        let mut next = || {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            s
        };
        let mut pairs = vec![(1.0, 3.0), (0.0, 5.0), (-0.0, 5.0), (f32::MAX, 0.5)];
        pairs.extend([(1.0, f32::MIN_POSITIVE), (f32::from_bits(1), 3.0), (f32::from_bits(3), 2.0)]);
        for _ in 0..1_000_000 {
            let (a, b) = (f32::from_bits(next()), f32::from_bits(next()));
            if a.is_finite() && b.is_finite() && b != 0.0 {
                pairs.push((a, b));
            }
        }
        for (a, b) in pairs {
            assert_eq!(divide(a, b).to_bits(), (a / b).to_bits(), "{a:e} / {b:e}");
        }
    }
}
