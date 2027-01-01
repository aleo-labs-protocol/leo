program test.aleo {
    fn field_signed_to_signed(x: field) -> i8 {
        let wide: i16 = x as i16;
        return wide as i8;
    }

    fn field_signed_wide(x: field) -> i64 {
        let wide: i128 = x as i128;
        return wide as i64;
    }

    fn field_unsigned_narrow(x: field) -> u8 {
        let wide: u16 = x as u16;
        return wide as u8;
    }

    fn field_signed_to_unsigned(x: field) -> u8 {
        let wide: i16 = x as i16;
        return wide as u8;
    }

    fn scalar_signed_to_signed(x: scalar) -> i8 {
        let wide: i16 = x as i16;
        return wide as i8;
    }

    fn group_signed_to_signed(x: group) -> i8 {
        let wide: i16 = x as i16;
        return wide as i8;
    }

    fn address_signed_to_signed(x: address) -> i8 {
        let wide: i16 = x as i16;
        return wide as i8;
    }

    fn computed_field_narrow(a: field, b: field) -> i8 {
        let sum: field = a + b;
        let wide: i16 = sum as i16;
        return wide as i8;
    }

    @noupgrade
    constructor() {}
}
