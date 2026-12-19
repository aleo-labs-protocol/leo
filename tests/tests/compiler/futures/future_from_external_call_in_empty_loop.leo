// An external call that returns a `Final` inside a loop with an empty range is removed by loop
// unrolling, so the entry point fn makes no such call and needs no final block.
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
    fn bound(k: u8) {
        for i: u8 in 0u8..0u8 {
            let f: Final = child.aleo::put(k + i);
        }
    }

    fn discarded(k: u8) {
        for i: u8 in 0u8..0u8 {
            child.aleo::put(k + i);
        }
    }

    @noupgrade
    constructor() {}
}
