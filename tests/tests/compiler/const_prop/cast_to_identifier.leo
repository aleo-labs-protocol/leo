// A constant field that encodes a valid identifier ("a") is cast at compile time.
program test.aleo {
    fn main() -> identifier {
        return 97field as identifier;
    }

    @noupgrade
    constructor() {}
}
