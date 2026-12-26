// A generic function that calls a generic function of another unit, such as
// `std`. Its body is monomorphized twice: once as a template and once for each
// set of const arguments. The second time, the call already names a concrete
// function that is not in the symbol table yet.

final fn edition_of::[N: u32](a: i8) -> u16 {
    return std::prog::edition::[main.aleo]();
}

final fn owner_of::[N: u32]() -> address {
    return std::prog::program_owner::[main.aleo]();
}

// The generic function is itself called from another generic function.
final fn nested::[N: u32](a: i8) -> u16 {
    return edition_of::[N](a) + edition_of::[3u32](a);
}

program main.aleo {
    mapping editions: u8 => u16;
    mapping owners: u8 => address;

    fn main(x: i8) -> Final {
        return final {
            editions.set(0u8, edition_of::[2u32](x));
            editions.set(1u8, nested::[4u32](x));
            owners.set(0u8, owner_of::[1u32]());
        };
    }

    @noupgrade
    constructor() {}
}
