/*
seed = 1

[case]
program = "smith_lu.aleo"
function = "call_opt_param"
input = ["3u8"]

[case]
program = "smith_lu.aleo"
function = "call_opt_return"
input = ["7u8"]

[case]
program = "smith_lu.aleo"
function = "call_opt_array_param"
input = ["3u8", "4u8"]

[case]
program = "smith_lu.aleo"
function = "call_opt_struct_field"
input = ["9u8"]
*/

// --- library: smith_lib --- //

export struct OptBox {
    item: u8?,
    tag: u32,
}

export fn unwrap_or_one(x: u8?) -> u8 {
    return x.unwrap_or(1u8);
}

export fn make_opt(k: u8) -> u8? {
    if k == 0u8 {
        return none;
    }
    return k;
}

export fn sum_opt_arr(xs: [u8?; 2]) -> u8 {
    return xs[0u32].unwrap_or(0u8) + xs[1u32].unwrap_or(0u8);
}

export fn read_box(b: OptBox) -> u8 {
    return b.item.unwrap_or(0u8) + b.tag as u8;
}

export fn make_box(x: u8?) -> OptBox {
    return OptBox { item: x, tag: 10u32 };
}

// --- Next Program --- //

program smith_lu.aleo {
    fn call_opt_param(k: u8) -> u8 {
        let r: u8? = k;
        return smith_lib::unwrap_or_one(r);
    }

    fn call_opt_return(k: u8) -> u8 {
        let r: u8? = smith_lib::make_opt(k);
        return r.unwrap_or(1u8);
    }

    fn call_opt_array_param(a: u8, b: u8) -> u8 {
        let arr: [u8?; 2] = [a, b];
        return smith_lib::sum_opt_arr(arr);
    }

    fn call_opt_struct_field(k: u8) -> u8 {
        let r: u8? = k;
        let b: smith_lib::OptBox = smith_lib::OptBox { item: r, tag: 10u32 };
        let b2: smith_lib::OptBox = smith_lib::make_box(smith_lib::make_opt(k));
        return smith_lib::read_box(b) + smith_lib::read_box(b2);
    }

    @noupgrade
    constructor() {}
}
