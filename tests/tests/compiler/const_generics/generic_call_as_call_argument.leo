// A generic call written as an argument of another call is monomorphized like
// any other generic call.

fn first::[N: u32](p: [u8; N]) -> u8 {
    return p[0u32];
}

fn inc(v: u8) -> u8 {
    return v + 1u8;
}

fn sum::[N: u32](a: u8, b: u8) -> u8 {
    return a + b + N as u8;
}

fn first_i8::[N: u32](p: [i8; N]) -> i8 {
    return p[0u32];
}

program main.aleo {
    // The argument of a call that is not generic.
    fn in_plain_call(x: u8) -> u8 {
        return inc(first::[2u32]([x, x]));
    }

    // The same instance is also called on its own.
    fn with_direct_call(x: u8) -> u8 {
        let y: u8 = first::[2u32]([x, x]);
        return inc(first::[2u32]([x, x])) + y;
    }

    // The argument of a generic call, and of a call nested in one.
    fn in_generic_call(x: u8) -> u8 {
        return sum::[1u32](first::[3u32]([x, x, x]), inc(first::[4u32]([x, x, x, x])));
    }

    // The argument of a library function.
    fn in_library_call(x: u8) -> i8 {
        return Deserialize::from_bits::[i8](std::serialize::to_bits_i8(first_i8::[2u32]([1i8, 2i8])));
    }

    @noupgrade
    constructor() {}
}
