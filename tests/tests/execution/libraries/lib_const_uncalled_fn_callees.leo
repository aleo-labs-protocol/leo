/*
seed = 1

[case]
program = "test.aleo"
function = "main"
input = ["3u8"]
*/

// --- library: helpers --- //

export fn double(x: u8) -> u8 {
    return x + x;
}

// --- Next Program --- //

// `offsets` declares a constant, so its uncalled functions are kept. What they call must be kept
// too, both in `std` and in other libraries.

// --- library: offsets --- //

export const OFFSET: u8 = 1u8;

export fn add_offset(x: u8) -> u8 {
    return x + offsets::OFFSET;
}

export fn uncalled_std() -> address {
    return std::ctx::id();
}

export fn uncalled_helper(x: u8) -> u8 {
    return helpers::double(x);
}

// --- Next Program --- //

program test.aleo {
    fn main(x: u8) -> u8 {
        return offsets::add_offset(x);
    }

    @noupgrade
    constructor() {}
}
