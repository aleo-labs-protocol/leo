program source.aleo {
    fn read_number() -> u16 {
        return 17u16;
    }

    @noupgrade
    constructor() {}
}

export fn first::[Length: u32](values: [u16; Length]) -> u16 {
    return values[0u32];
}

// --- Next Module: helpers.leo --- //

export fn last::[Length: u32](values: [u16; Length]) -> u16 {
    return values[Length - 1u32];
}

// --- Next Program --- //

import source.aleo;

program consumer.aleo {
    fn read_number() -> u16 {
        let number = source.aleo::read_number();
        if false {
            return fallback::[1u32]([42u16]);
        }
        return number;
    }

    @noupgrade
    constructor() {}
}

fn fallback::[Length: u32](values: [u16; Length]) -> u16 {
    return values[0u32];
}
