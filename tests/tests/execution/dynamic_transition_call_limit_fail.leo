/*
[case]
program = "caller.aleo"
function = "main"
input = ["512089499423744773612641field", "1u64"]
*/

export interface Minter {
    fn mint(amount: u64) -> u64;
}

program tokendep.aleo: Minter {
    fn mint(amount: u64) -> u64 {
        return amount;
    }

    @noupgrade
    constructor() {}
}

// --- Next Program --- //
import tokendep.aleo;

program caller.aleo {
    fn main(target: field, x: u64) -> u64 {
        let acc: u64 = 0u64;
        for i: u32 in 0u32..30u32 {
            acc = acc + tokendep.aleo::mint(x);
        }
        acc = acc + tokendep.aleo::Minter@(target)::mint(x);
        return acc;
    }

    @noupgrade
    constructor() {}
}
