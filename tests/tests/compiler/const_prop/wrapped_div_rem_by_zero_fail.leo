export const A: u8 = 0u8.div_wrapped(0u8);

export const B: i32 = 1i32.rem_wrapped(0i32);

program test.aleo {
    fn main() -> u8 {
        return 0u8;
    }

    @noupgrade
    constructor() {}
}
