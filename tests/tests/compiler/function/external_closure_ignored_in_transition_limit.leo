program helper.aleo {
    fn entry(x: u64) -> u64 {
        return x + 1u64;
    }

    @noupgrade
    constructor() {}
}

export fn inc(x: u64) -> u64 {
    return x + 1u64;
}

// --- Next Program --- //
import helper.aleo;

program main.aleo {
    fn main(x: u64) -> u64 {
        let a0: u64 = helper.aleo::entry(x);
        let a1: u64 = helper.aleo::inc(a0);
        let a2: u64 = helper.aleo::inc(a1);
        let a3: u64 = helper.aleo::inc(a2);
        let a4: u64 = helper.aleo::inc(a3);
        let a5: u64 = helper.aleo::inc(a4);
        let a6: u64 = helper.aleo::inc(a5);
        let a7: u64 = helper.aleo::inc(a6);
        let a8: u64 = helper.aleo::inc(a7);
        let a9: u64 = helper.aleo::inc(a8);
        let a10: u64 = helper.aleo::inc(a9);
        let a11: u64 = helper.aleo::inc(a10);
        let a12: u64 = helper.aleo::inc(a11);
        let a13: u64 = helper.aleo::inc(a12);
        let a14: u64 = helper.aleo::inc(a13);
        let a15: u64 = helper.aleo::inc(a14);
        let a16: u64 = helper.aleo::inc(a15);
        let a17: u64 = helper.aleo::inc(a16);
        let a18: u64 = helper.aleo::inc(a17);
        let a19: u64 = helper.aleo::inc(a18);
        let a20: u64 = helper.aleo::inc(a19);
        let a21: u64 = helper.aleo::inc(a20);
        let a22: u64 = helper.aleo::inc(a21);
        let a23: u64 = helper.aleo::inc(a22);
        let a24: u64 = helper.aleo::inc(a23);
        let a25: u64 = helper.aleo::inc(a24);
        let a26: u64 = helper.aleo::inc(a25);
        let a27: u64 = helper.aleo::inc(a26);
        let a28: u64 = helper.aleo::inc(a27);
        let a29: u64 = helper.aleo::inc(a28);
        let a30: u64 = helper.aleo::inc(a29);
        let a31: u64 = helper.aleo::inc(a30);
        let a32: u64 = helper.aleo::inc(a31);
        let a33: u64 = helper.aleo::inc(a32);
        let a34: u64 = helper.aleo::inc(a33);
        return a34;
    }

    @noupgrade
    constructor() {}
}
