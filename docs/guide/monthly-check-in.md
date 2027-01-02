# Your monthly check-in

Once a month, sit down with your money. It takes a few steps. Do them in this order.

**You need:** this month's files from your bank and cards, and each account's balance. A **balance** is how much is in
it, or how much you owe.

## 1. Bring in the month

[Import a file](import.md) for each bank account and card.

## 2. Sort everything

1. Click **Rules**, then **Apply Rules**.
2. Click **Transactions**. Sort anything that still says **Uncategorized**. [Here's how](categories.md).
3. Look for card payments. A card payment is not spending or pay. It should be a **transfer**, which only moves money.
   [Fix them like this](import.md#when-you-pay-a-credit-card). In our example we did this for a $60 payment to the Green
   Card.

## 3. Reconcile

**Reconcile** means: check that the app and your bank agree.

Your bank sends a **statement**. It's a list of what happened, with the balance on the last day. You can also use the
balance on your bank's website.

1. Click **Reconcile** on the left.
2. Click the account.
3. In **Statement Date**, pick the day your balance is from.
4. In **Statement Balance**, type the number from your bank. For a credit card, type what you owe with a minus sign,
   like `-450.00`.
5. Click **Start Reconciliation**.

![Everyday Checking with a statement date and 3138.80 typed in](images/checkin-reconcile-start.png)

6. You see a list. These are things the bank hasn't checked off yet. Things from your bank file are already checked
   off, so they're not here. Transfers, bills and things you typed in are.
7. Tick each one that is also on your bank's statement.
8. Watch **Difference**. When it says **$0.00**, you and the bank agree.
9. Click **Complete Reconciliation**, then **Done**.

![Both card payments ticked and the difference at 0.00](images/checkin-reconcile-done.png)

Our bank said $3,138.80. At first the difference was $210.00. That was our two card payments, $60.00 and $150.00.
After we ticked both, it was $0.00.

Ticked things are now **cleared**, which means the bank has seen them.

## 4. Check your debts

Make your payments. Then type each loan's new balance. [Here's how](debt-snowball.md#once-a-month).

## 5. Plan next month

Click **Budgets**, then ▶. Click **Copy Last Month**, then **Apply Rollover**.
[More about budgets](budgets.md#save-whats-left-for-next-month).

## 6. Look at how you did

Click **Dashboard**. The button at the top right shows the month, like **January 2027**. To see another month:

1. Click that button. A small calendar opens.
2. Use ‹ and › to pick the year.
3. Click the month.

To come back, open it again and click **This month**.

![The dashboard for January with a box around the month button, income, expenses and two charts](images/checkin-dashboard.png)

- **Income** is the money that came in: **$1,800.00**.
- **Expenses** is the money you spent: **$514.60**.
- **Net** is what's left over: **$1,285.40**.

The ring shows which categories took the most.

For more, click **Reports**. Pick a time, like **Last Month** or **This Year**. Then pick **Income/Expense**,
**Categories**, **Cash Flow**, **Net Worth**, **Tags** or **Payees**. *Net worth* is what you have minus what you owe.

To keep a report as a file, click **Export CSV** or **Export JSON** at the top, and pick where to save it. **CSV** opens
in programs like Excel. **JSON** is for other computer programs.

## 7. Save a copy

[Make a backup](backup.md).

## Something looks wrong?

**The difference is not $0.00.** **Complete Reconciliation** stays gray until it is. Check these:

- Is something on your statement missing from the app? Add it on the **Transactions** page.
- Is something in the app twice? Delete one. The app won't delete anything you already reconciled, so your old checks stay right.
- Is the balance you typed right? A card needs a minus sign.
- Was your [opening balance](accounts.md) right?

After you fix something, click **Cancel** and start again.

**The bank hasn't taken something yet.** Leave it unticked. It will be there next month.

**Next:** [Find things and ask questions](search.md)
