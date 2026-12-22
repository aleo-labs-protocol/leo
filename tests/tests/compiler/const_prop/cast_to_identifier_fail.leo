// Zero is not a valid identifier, so this constant cast can never succeed.
program test.aleo {
    fn main() -> identifier {
        return 0field as identifier;
    }

    @noupgrade
    constructor() {}
}
