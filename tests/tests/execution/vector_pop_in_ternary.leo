/*
[case]
program = "st_pop.aleo"
function = "main"
input = ["false"]

[case]
program = "st_pop.aleo"
function = "main"
input = ["true"]

[case]
program = "st_pop.aleo"
function = "two_vecs"
input = ["true"]

[case]
program = "st_pop.aleo"
function = "two_vecs"
input = ["false"]

[case]
program = "st_pop.aleo"
function = "nested_ternary"
input = ["true", "false"]

[case]
program = "st_pop.aleo"
function = "nested_ternary"
input = ["false", "true"]

[case]
program = "st_pop.aleo"
function = "nested_ternary"
input = ["true", "true"]

[case]
program = "st_pop.aleo"
function = "same_vec"
input = ["true"]

[case]
program = "st_pop.aleo"
function = "same_vec"
input = ["false"]

[case]
program = "st_pop.aleo"
function = "pop_empty"
input = ["true"]

[case]
program = "st_pop.aleo"
function = "pop_empty"
input = ["false"]
*/

program st_pop.aleo {
    storage vec: [u32];
    storage vec1: [u32];
    storage vec2: [u32];
    storage same: [u32];
    storage empty_vec: [u32];

    fn main(take: bool) -> Final {
        return final {
            let len_before: u32 = vec.len();
            vec.push(99u32);
            let popped: u32? = take ? vec.pop() : none;
            assert(popped == (take ? 99u32 : none));
            assert(vec.len() == len_before + (take ? 0u32 : 1u32));
        };
    }

    fn two_vecs(use_first: bool) -> Final {
        return final {
            let len1_before: u32 = vec1.len();
            let len2_before: u32 = vec2.len();
            vec1.push(10u32);
            vec2.push(20u32);
            let popped: u32? = use_first ? vec1.pop() : vec2.pop();
            assert(popped.unwrap_or(0u32) == (use_first ? 10u32 : 20u32));
            assert(vec1.len() == len1_before + (use_first ? 0u32 : 1u32));
            assert(vec2.len() == len2_before + (use_first ? 1u32 : 0u32));
        };
    }

    fn nested_ternary(c1: bool, c2: bool) -> Final {
        return final {
            let len_before: u32 = vec.len();
            vec.push(55u32);
            let popped: u32? = c1 ? (c2 ? vec.pop() : none) : none;
            let should_pop: bool = c1 && c2;
            assert(popped == (should_pop ? 55u32 : none));
            assert(vec.len() == len_before + (should_pop ? 0u32 : 1u32));
        };
    }

    fn same_vec(cond: bool) -> Final {
        return final {
            same.push(30u32);
            same.push(31u32);
            let popped: u32? = cond ? same.pop() : same.pop();
            assert(popped.unwrap_or(0u32) == 31u32);
            assert(same.len() == 1u32);
            let second: u32? = same.pop();
            assert(second.unwrap_or(0u32) == 30u32);
            assert(same.len() == 0u32);
        };
    }

    fn pop_empty(take: bool) -> Final {
        return final {
            let popped: u32? = take ? empty_vec.pop() : none;
            assert(popped == none);
            assert(empty_vec.len() == 0u32);
        };
    }

    @noupgrade
    constructor() {}
}
