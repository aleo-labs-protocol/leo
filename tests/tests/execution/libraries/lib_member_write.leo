/*
[case]
program = "member_write.aleo"
function = "write_array"
input = ["3u8", "5u8"]

[case]
program = "member_write.aleo"
function = "write_struct"
input = ["3u8", "5u8"]
*/

// --- library: member_lib --- //

export fn edit_array(x: u8, y: u8) -> u8 {
    let values: [u8; 2] = [x, y];
    values[0u32] = values[1u32] + 1u8;
    return values[0u32] + values[1u32];
}

// --- Next Module: pairs.leo --- //

export struct Pair {
    first: u8,
    second: u8,
}

export fn edit_pair(pair: Pair) -> u8 {
    pair.first = pair.second + 2u8;
    return pair.first + pair.second;
}

// --- Next Program --- //

program member_write.aleo {
    fn write_array(x: u8, y: u8) -> u8 {
        return member_lib::edit_array(x, y);
    }

    fn write_struct(x: u8, y: u8) -> u8 {
        let pair = member_lib::pairs::Pair { first: x, second: y };
        return member_lib::pairs::edit_pair(pair);
    }

    @noupgrade
    constructor() {}
}
