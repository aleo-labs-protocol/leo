// An entry point fn without a final block cannot run a `Final` returned by an external
// call. Each of these compiled, and snarkVM then rejected the deployment because the
// function has no finalize block (#29715).
program child.aleo {
    mapping m: u8 => u8;

    fn put(k: u8) -> (u8, Final) {
        return (k, final { m.set(k, k); });
    }

    @noupgrade
    constructor() {}
}

// --- Next Program --- //
import child.aleo;

program parent.aleo {
    // The `Final` is dropped.
    fn dropped(k: u8) -> u8 {
        let (x, f): (u8, Final) = child.aleo::put(k);
        return x;
    }

    // The `Final` is returned as is, instead of being run in a final block.
    fn returned(k: u8) -> Final {
        let (x, f): (u8, Final) = child.aleo::put(k);
        return f;
    }

    // The `Final` stays inside a tuple variable.
    fn in_tuple(k: u8) -> u8 {
        let r: (u8, Final) = child.aleo::put(k);
        return r.0;
    }

    @noupgrade
    constructor() {}
}
