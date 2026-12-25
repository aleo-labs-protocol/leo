// A loop bound that is not a constant is reported, rather than the unrun `Final` in the
// loop's body.
program child.aleo {
    mapping m: u8 => u8;

    fn put(k: u8) -> Final {
        return final { m.set(k, k); };
    }

    @noupgrade
    constructor() {}
}

// --- Next Program --- //
import child.aleo;

program parent.aleo {
    fn main(n: u8) {
        for i: u8 in 0u8..n {
            child.aleo::put(i);
        }
    }

    @noupgrade
    constructor() {}
}
