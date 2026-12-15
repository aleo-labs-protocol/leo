// Negative unsuffixed literals outside the target type's range are still rejected.
program test.aleo {
    fn main(x: u8) -> u8 {
        let a: u8 = -1;
        let b: i8 = -129;
        let c: i16 = -32769;
        return x;
    }

    @noupgrade
    constructor() {}
}
