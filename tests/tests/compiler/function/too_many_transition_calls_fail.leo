program tokendep.aleo {
    record Token {
        owner: address,
        amount: u64,
    }

    fn mint(amount: u64) -> Token {
        return Token { owner: std::ctx::signer(), amount: amount };
    }

    @noupgrade
    constructor() {}
}

// --- Next Program --- //
import tokendep.aleo;

program main.aleo {
    fn main(x: u64) -> u64 {
        for i: u32 in 0u32..31u32 {
            let t: tokendep.aleo::Token = tokendep.aleo::mint(x);
        }
        return x;
    }

    @noupgrade
    constructor() {}
}
