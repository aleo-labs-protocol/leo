/*
[case]
program = "test.aleo"
function = "get_or_default"
input = ["5u8"]

[case]
program = "test.aleo"
function = "get_or_default"
input = ["5u8"]
seed_mapping = ["m", "5u8", "42u8"]

[case]
program = "test.aleo"
function = "inverted_guard"
input = ["5u8"]

[case]
program = "test.aleo"
function = "inverted_guard"
input = ["5u8"]
seed_mapping = ["m", "5u8", "42u8"]

[case]
program = "test.aleo"
function = "computed_branch"
input = ["5u8"]

[case]
program = "test.aleo"
function = "computed_branch"
input = ["5u8"]
seed_mapping = ["m", "5u8", "42u8"]

[case]
program = "test.aleo"
function = "assert_if_present"
input = ["5u8"]

[case]
program = "test.aleo"
function = "guarded_by_flag"
input = ["5u8", "false"]

[case]
program = "test.aleo"
function = "guarded_by_flag"
input = ["5u8", "true"]

[case]
program = "test.aleo"
function = "unconditional_get"
input = ["5u8"]
*/

program test.aleo {
    mapping m: u8 => u8;

    fn dummy(x: u32) -> u32 {
        return x;
    }

    view fn get_or_default(k: u8) -> u8 {
        if m.contains(k) {
            return m.get(k);
        }
        return 77u8;
    }

    view fn inverted_guard(k: u8) -> u8 {
        if !m.contains(k) {
            return 77u8;
        }
        return m.get(k);
    }

    view fn computed_branch(k: u8) -> u8 {
        if m.contains(k) {
            let v: u8 = m.get(k);
            return v + 1u8;
        }
        return 77u8;
    }

    view fn assert_if_present(k: u8) -> u8 {
        if m.contains(k) {
            assert_eq(m.get(k), 5u8);
        }
        return 77u8;
    }

    view fn guarded_by_flag(k: u8, flag: bool) -> u8 {
        if flag {
            return m.get(k);
        }
        return 77u8;
    }

    view fn unconditional_get(k: u8) -> u8 {
        return m.get(k);
    }

    @noupgrade
    constructor() {}
}
