/*
[case]
program = "halt_message_with_ledger.aleo"
function = "checked_sub"
input = ["1u8"]
*/
// The mapping write makes the test run with a ledger, which reports halts separately.
program halt_message_with_ledger.aleo {
    mapping amounts: u8 => u8;

    fn checked_sub(amount: u8) -> Final {
        let difference: u8 = 0u8 - amount;
        return final { amounts.set(0u8, difference); };
    }

    @noupgrade
    constructor() {}
}
