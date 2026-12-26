// A variable bound by tuple destructuring can be reassigned only in an `else` branch.
// The phi function's `then` operand is the destructured binding, which needs a type.

program test.aleo {
    fn else_only(x: u32, c: bool) -> u32 {
        let (a, b): (u32, u32) = (x, 1u32);
        if c {
        } else {
            b = 7u32;
        }
        return a + b;
    }

    @noupgrade
    constructor() {}
}
