/*
[case]
program = "optional_call_coercion.aleo"
function = "eval_calls"
input = ["true", "5u8"]

[case]
program = "optional_call_coercion.aleo"
function = "eval_calls"
input = ["false", "10u8"]

[case]
program = "optional_call_coercion.aleo"
function = "eval_unwrap_or"
input = ["true", "7u8"]

[case]
program = "optional_call_coercion.aleo"
function = "eval_unwrap_or"
input = ["false", "2u8"]
*/

fn id(x: u8) -> u8 {
    return x;
}

fn take_opt(x: u8?) -> u8 {
    return x.unwrap_or(0u8);
}

fn some_u8(x: u8) -> u8? {
    return x;
}

fn maybe_none(x: u8) -> u8? {
    return x > 5u8 ? x : none;
}

program optional_call_coercion.aleo {
    fn eval_calls(cond: bool, k: u8) -> u8 {
        let a: u8? = k;
        let b: u8? = id(k);
        let c: u8? = cond ? k : id(k);
        let d: [u8?; 2] = [k, id(k)];
        let e: u8 = take_opt(id(k));
        let f: address? = std::ctx::caller();
        assert(f != none);
        let s: u8 = a.unwrap_or(0u8) + b.unwrap_or(0u8) + c.unwrap_or(0u8) + e;
        let t: u8 = d[0u32].unwrap_or(0u8) + d[1u32].unwrap_or(0u8);
        return s + t;
    }

    fn eval_unwrap_or(cond: bool, k: u8) -> u8 {
        let a: u8? = maybe_none(k);
        let p: u8? = some_u8(k).unwrap_or(1u8);
        let q: u8? = a.unwrap_or(cond ? 3u8 : 4u8);
        let r: u8? = p.unwrap();
        return q.unwrap_or(0u8) + r.unwrap_or(0u8);
    }

    @noupgrade
    constructor() {}
}
