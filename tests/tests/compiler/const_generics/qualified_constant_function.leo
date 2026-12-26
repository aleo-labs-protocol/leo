fn plus::[N: u32]() -> u32 {
    return N + limits::N;
}

program example.aleo {
    fn main() -> u32 {
        return plus::[3u32]();
    }

    @noupgrade
    constructor() {}
}

// --- Next Module: limits.leo --- //

export const N: u32 = 7u32;
