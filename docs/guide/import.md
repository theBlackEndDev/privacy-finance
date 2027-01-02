# Bring in your bank history

You don't have to type in everything you buy. Your bank can give you a list, and the app can read it.

The list is called a **CSV file**. It's a simple table with dates, names and amounts.

**You need:** a CSV file from your bank. To practice first, save our
[example file](examples/bank-example.csv).

## 1. Get the file from your bank

1. Sign in to your bank's website.
2. Open your account and look for **Download** or **Export**.
3. Pick the dates you want. Start on the same day you used for your opening balance.
4. Choose **CSV** and save the file.

Do this once for each account.

## 2. Choose the file

1. Click **Import** on the left.
2. Click **Browse…** and pick your file.
3. Under **Import into Account**, pick the account the file came from.
4. Click **Preview →**.

![Step 1 with the example file and Everyday Checking picked](images/import-1-file.png)

## 3. Look at the list

Does it look like your bank's list? Then click **Map Columns →**.

![Step 2 showing the first rows of the file](images/import-2-preview.png)

## 4. Tell the app what each column means

Your bank picks its own names for the columns, so you match them up. The app makes a guess first. Check these things:

1. **The column with store names** should say **Payee**. *Payee* means who got the money. Banks often call this column
   "Description", so you may need to change it.
2. **Date format** should look like the dates in your file. For dates like 01/31/2027, pick **MM/DD/YYYY**.
3. **The money column** should say **Amount (single)**. If your file has one column for money out and one for money in,
   use **Debit (outflow)** and **Credit (inflow)**.
4. **Is this a credit card file?** Look at something you bought. If its amount has no minus sign, set **Amount format** to
   **Single column (positive = expense)**.

![Step 3 with Description matched to Payee and the date format set](images/import-3-map.png)

Click **Import →**.

## 5. See what happened

![Step 4 showing 6 imported, 0 duplicates and 0 errors](images/import-4-results.png)

- **Imported** is how many new things were added.
- **Duplicates** were already in the app, so they were skipped. Importing the same file twice won't count anything twice.
- **Matched to bills** shows up when a row is a [recurring bill](budgets.md) you set up. It's counted once, not twice.
- **Errors** are rows the app couldn't read.

Click **View Transactions** to see your list. Red is money you spent. Green is money you got.

![The list of imported transactions](images/import-5-transactions.png)

## 6. Check the total

Click **Accounts**. The balance should match your bank's balance for the last day in your file.

In our example, we started with $2,000.00. After the file, we have **$3,348.80**.

## Something went wrong?

**Undo it.** On the results page, click **Undo Import**, then **Remove Transactions**. Everything from that file goes away, and you can try again.
Recurring bills it matched stay.
You can only do this before you leave the results page, so look at the numbers first.

**Every row is an error.** The date format is probably wrong. Go through the steps again and pick the one that looks like
the dates in your file.

**Things you bought on a credit card are green.** Some card companies write purchases as plus numbers, so the app thinks
you got that money. To fix it, use **Undo Import** and go through the steps again. In step 3, set **Amount format** to
**Single column (positive = expense)**.

![Step 3 with the amount format set to positive = expense](images/import-card-flip.png)

**The balance doesn't match.** Your opening balance may be from a different day than the first day in the file. Click
**Accounts**, then **Edit**, and fix the opening balance.

## When you pay a credit card

Paying a card isn't spending. You already counted the things you bought. The payment only moves money from your bank to
the card. The app calls this a **transfer**.

If you import a bank file and a card file, the same payment shows up in both. The bank says money went out, and the card
says money came in. To count it the right way:

1. Click **Transactions** and find both rows.
2. Click each one and delete it.
3. Click **⇅ Transfer**. Pick your bank under **From** and the card under **To**, type the amount and the date, and click
   **Transfer**.

![The transfer box moving 150 from Everyday Checking to Blue Card](images/debt-transfer.png)

**Next:** [Sort your spending](categories.md)
