/*
[case]
program = "cast_chain.aleo"
function = "field_i16_i8_fits"
input = ["127field"]

[case]
program = "cast_chain.aleo"
function = "field_i16_i8_halts"
input = ["128field"]

[case]
program = "cast_chain.aleo"
function = "field_u16_i8_halts"
input = ["128field"]

[case]
program = "cast_chain.aleo"
function = "scalar_i16_i8_halts"
input = ["128scalar"]
*/

program cast_chain.aleo {
    fn field_i16_i8_fits(x: field) -> i8 {
        return x as i16 as i8;
    }

    fn field_i16_i8_halts(x: field) -> i8 {
        return x as i16 as i8;
    }

    fn field_u16_i8_halts(x: field) -> i8 {
        return x as u16 as i8;
    }

    fn scalar_i16_i8_halts(x: scalar) -> i8 {
        return x as i16 as i8;
    }

    @noupgrade
    constructor() {}
}
