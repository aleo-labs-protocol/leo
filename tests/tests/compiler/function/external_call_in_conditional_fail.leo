program dep.aleo {
    record Token {
        owner: address,
        amount: u64,
    }

    fn mint(owner: address, amount: u64) -> Token {
        return Token { owner: owner, amount: amount };
    }

    @noupgrade
    constructor() {}
}

// --- Next Program --- //
import dep.aleo;

program test.aleo {
    fn maybe_mint(c: bool, to: address, amt: u64) -> u64 {
        let out: u64 = 0u64;
        if c {
            let t: dep.aleo::Token = dep.aleo::mint(to, amt);
            out = t.amount;
        }
        return out;
    }

    fn mint_after_guard(c: bool, to: address, amt: u64) -> u64 {
        if !c {
            return 0u64;
        }
        let t: dep.aleo::Token = dep.aleo::mint(to, amt);
        return t.amount;
    }

    @noupgrade
    constructor() {}
}
