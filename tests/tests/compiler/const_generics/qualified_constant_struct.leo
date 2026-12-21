// --- library: helpers --- //

export struct Sized::[N: u32] {
    a: [u8; limits::N],
    b: [u8; N],
}

// --- Next Module: limits.leo --- //

export const N: u32 = 7u32;

// --- Next Program --- //

program example.aleo {
    fn main(x: helpers::Sized::[3u32]) -> u8 {
        return x.a[0u32];
    }

    @noupgrade
    constructor() {}
}
