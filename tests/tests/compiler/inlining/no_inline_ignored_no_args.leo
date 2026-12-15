// A snarkVM closure needs at least one input, so these are inlined anyway.

@no_inline
fn no_args() -> u8 {
    return 3u8;
}

@no_inline
fn only_empty_args(empty: [u8; 0]) -> u8 {
    return 4u8;
}

program test.aleo {
    fn main(x: u8) -> u8 {
        let empty: [u8; 0] = [];
        return no_args() + no_args() + only_empty_args(empty) + only_empty_args(empty) + x;
    }

    @noupgrade
    constructor() {}
}
