/*
[case]
program = "test_main.aleo"
function = "t"
input = []
*/

program tokendep.aleo {
    fn mint(amount: u64) -> u64 {
        return amount + 1u64;
    }

    @noupgrade
    constructor() {}
}

// --- Next Program --- //
import tokendep.aleo;

program mid.aleo {
    fn mid(x: u64) -> u64 {
        let acc: u64 = x;
        for i: u32 in 0u32..14u32 {
            acc = acc + tokendep.aleo::mint(x);
        }
        return acc;
    }

    @noupgrade
    constructor() {}
}

// --- Next Program --- //
import mid.aleo;

program test_main.aleo {
    fn t() -> u64 {
        let a: u64 = mid.aleo::mid(1u64);
        let b: u64 = mid.aleo::mid(2u64);
        assert(a == 29u64);
        assert(b == 44u64);
        return a + b;
    }

    @noupgrade
    constructor() {}
}
