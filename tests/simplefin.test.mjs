// SimpleFIN against a stand-in: nothing leaves this computer.
import { test } from "node:test";
import assert from "node:assert/strict";
import { accounts, cents, claim, join2, sort } from "../tools/simplefin.mjs";

const at = (day) => new Date(`2026-10-${day}T12:00:00`).getTime() / 1000;
const list = [
  { id: "chk", name: "Checking", balance: "1,200.05", "balance-date": at("09"), transactions: [
    { posted: at("02"), amount: "-12.50", payee: 'SHOP "A", INC', description: "x" },
    { posted: at("03"), amount: "900.00", description: "ACME PAYROLL" },
    { posted: at("04"), amount: "40.00", description: "FROM A FRIEND" },
    { posted: 0, amount: "-7.00", description: "PENDING", pending: true }] },
  { id: "visa", name: "Visa", balance: "-300.10", "balance-date": at("09"), transactions: [
    { posted: at("05"), transacted_at: at("04"), amount: "-0.07", description: "GUM" },
    { posted: at("06"), amount: "50.00", description: "PAYROLL-LIKE PAYMENT" }] },
  { id: "old", name: "Old", balance: "1.00", "balance-date": at("09"), transactions: [{ posted: at("02"), amount: "-1.00", description: "NOT USED" }] },
];
const settings = { paycheck: "payroll", accounts: { chk: { use: true, balance: "checking" }, visa: { use: true, card: true, balance: "visa" }, old: { use: false } } };

test("only money spent is loaded, with the paycheck and the balances beside it", () => {
  const v = sort(list, settings);
  assert.equal(v.csv, 'date,merchant,amount\n2026-10-02,"SHOP ""A"", INC",12.50\n2026-10-04,"GUM",0.07\n');
  assert.deepEqual(v.checks, [["2026-10-03", 90000]]);
  assert.deepEqual(v.balances.map((b) => [b.id, b.cents, b.asOf]), [["checking", 120005, "2026-10-09"], ["visa", 30010, "2026-10-09"]]);
  assert.deepEqual(["-0.07", "5", "+1.5", ".5"].map(cents), [-7, 500, 150, 50]);
  assert.throws(() => cents("abc"));
  // A purchase from before the first day would make peek drop that day's others.
  assert.equal(sort(list, settings, "2026-10-03", "2026-10-31").csv, 'date,merchant,amount\n2026-10-04,"GUM",0.07\n');
  assert.equal(sort(list, settings, "2026-10-01", "2026-10-02").csv.split("\n").length, 3);
});

test("a card refund is counted, a payment to the card is not, and an overdrawn account is below zero", () => {
  const v = sort([
    { id: "visa", name: "Visa", balance: "-1.00", "balance-date": at("09"), transactions: [
      { posted: at("05"), amount: "3.05", description: "SHOP RETURN" }, { posted: at("05"), amount: "0.00", description: "CARD CHECK" },
      ...["Payment Thank You-Mobile", "AUTOPAY 123", "ONLINE TRANSFER"].map((description) => ({ posted: at("06"), amount: "50.00", description })),
      { posted: at("06"), amount: "50.00", payee: "Bank", description: "CRD PMT" }] },
    { id: "chk", name: "Checking", balance: "-12.05", "balance-date": at("09"), transactions: [{ posted: at("05"), amount: "20.00", description: "SHOP RETURN" }] },
  ], settings);
  assert.equal(v.csv, 'date,merchant,amount\n2026-10-05,"SHOP RETURN",-3.05\n');
  assert.equal(v.balances.find((b) => b.id === "checking").cents, -1205);
});

test("two months join into one, without counting a purchase twice", () => {
  const month = (balance, ...ids) => [{ id: "a", balance, transactions: ids.map((id) => ({ id })) }];
  const [a] = join2(month("1", "x", "y"), month("2", "y", "z"));
  assert.deepEqual([a.balance, a.transactions.map((t) => t.id)], ["2", ["x", "y", "z"]]);
  assert.deepEqual(join2([], month("2", "z")), [], "an account missing from one answer is not half loaded");
});

test("the password goes in a header, and never in an address or a message", async () => {
  const seen = [];
  globalThis.fetch = async (u, o) => { seen.push([String(u), o]); return o.method === "POST" ? new Response("https://" + "user:p%40ss" + "@bank.example.com/simplefin\n") : new Response("", { status: 403 }); };
  const address = await claim(Buffer.from("https://bank.example.com/claim/1").toString("base64"));
  await assert.rejects(accounts(address, { "start-date": 1 }), (e) => /setup again/.test(e.message) && !/p%40ss|p@ss/.test(e.message));
  assert.equal(seen[1][0], "https://bank.example.com/simplefin/accounts?start-date=1");
  assert.equal(seen[1][1].headers.Authorization, "Basic " + Buffer.from("user:p@ss").toString("base64"));
  await assert.rejects(claim(Buffer.from("http://bank.example.com/claim/1").toString("base64")), /not lead to an https/);
  assert.equal(seen.length, 2, "nothing is sent to an address that is not https");
});
