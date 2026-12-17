/*
[case]
program = "member_writes.aleo"
function = "compute"
input = ["3u8"]
*/

// --- library: member_lib --- //

export fn update_array(x: u8) -> u8 {
    let values: [u8; 2] = [x, x];
    values[0u32] = 1u8;
    return values[0u32] + values[1u32];
}

// --- Next Module: fields.leo --- //

struct Pair {
    first: u8,
    second: u8,
}

export fn update_field(x: u8) -> u8 {
    let pair: Pair = Pair { first: x, second: x };
    pair.first = 2u8;
    return pair.first + pair.second;
}

// --- Next Program --- //

program member_writes.aleo {
    fn compute(x: u8) -> (u8, u8) {
        return (member_lib::update_array(x), member_lib::fields::update_field(x));
    }

    @noupgrade
    constructor() {}
}
