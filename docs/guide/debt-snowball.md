# Pay off debt with the snowball

A **debt** is money you borrowed and have to pay back. This page helps you make a plan to pay back all of it.

**You need:** a bill or statement for each debt.

> **Don't see Debt Payoff on the left?** You have an older version.
> [Get the newest one](https://github.com/theBlackEndDev/privacy-finance/releases/latest).

## How a snowball works

Roll a small snowball down a hill. It picks up snow and gets bigger and bigger. You can pay off debt the same way:

1. Pay a little on **every** debt each month.
2. Pay **extra** on the smallest one.
3. When the smallest one is gone, take the money you were paying on it and add it to the next one.
4. Keep going. Each payment is bigger than the last.

The trick is to pay the **same total** every month, even after a debt is gone.

## Words to know

| Word | What it means |
| --- | --- |
| **Minimum payment** | The smallest amount you must pay each month. It's on your bill. |
| **Interest** | Extra money you pay for borrowing. |
| **APR** | How fast interest grows. A bigger number costs you more. It's on your bill. |
| **Mortgage** | A loan used to buy a home. |

## 1. Open Debt Payoff

Click **Debt Payoff** on the left. The app already found some debts for you. Click **Add** next to the first one.

![Three suggested debts, with a box around the first Add button](images/debt-suggestions.png)

It finds:

- your credit card accounts
- bills you marked as a debt on the **Recurring** page
- anything you paid that has the **Debt** tag

## 2. Add a credit card

The app fills in the name and how much you owe. You add:

- **APR:** copy it from your bill. Ours is 18, so we typed `18`.
- **Minimum monthly payment:** ours is $50.
- **New charges per month:** about how much you still buy with this card each month. Leave it empty if you stopped using it.

![The Blue Card form filled in](images/debt-add-card.png)

Click **Save**. Do the same for your other cards.

## 3. Add a car loan or other loan

Click **+ Add Debt**, or **Add** if the app found it. Type how much you still owe, the APR and the monthly payment.

In **Payee on your transactions**, type the name you see in your transactions when you pay this loan. Ours is
*Car Loan Co*. Then the app can tell when you've paid.

## 4. Add your mortgage

Pick **Mortgage** as the type.

Your house payment may have extra parts for taxes and insurance, called **escrow**. Leave those out. Look on your bill for
**principal and interest** and type only that amount.

![The mortgage form filled in](images/debt-add-mortgage.png)

## 5. Add a little extra

Can you pay more than the minimums? Type how much in **Extra per month**. Even $20 helps. We typed `100`.

## 6. Read your plan

![The finished plan with four debts](images/debt-plan.png)

- **Pay every month** is your total. Ours is **$1,580**. That's $1,480 in payments plus $100 extra.
- **Pay this month** tells you what to pay on each debt.
- **Paid off** is the month each debt will be gone.

Now watch the snowball grow:

| When | What happens | Payment |
| --- | --- | --- |
| Now | We pay $50 plus $100 extra on the Blue Card. | $150 |
| June 2027 | The Blue Card is gone. Its $150 joins the Green Card's $60. | $210 |
| January 2028 | The Green Card is gone. Its $210 joins the car loan's $220. | $430 |
| October 2028 | The car loan is gone. Its $430 joins the mortgage's $1,150. | $1,580 |

We never pay more than $1,580 a month. But the home loan is paid off in **2042**, not **2052**. We also save about
**$72,000** in interest.

## 7. Pay your debts

**The app can't pay for you.** Pay each one on your bank's or card's website, using the numbers in **Pay this month**.

Then put the payment in the app:

- **For a card,** add a transfer. [Here's how](import.md#when-you-pay-a-credit-card).
- **For a loan,** [import it](import.md) from your bank.

The app shows how much you've paid so far this month.

![The Blue Card showing 150 dollars paid so far](images/debt-paid.png)

## Which debt should go first?

Look at **Payoff order** near the bottom. You can pick:

- **Smallest balance first.** This is the snowball. You finish your first debt sooner, and that feels great.
- **Highest rate first.** You pay the debt with the biggest APR first. This often costs less.

![The payoff order table comparing both ways](images/debt-order.png)

The app does the math for you. In our example, highest rate first saves $45.56. That's a small difference, so pick the
one you'll stick with. The mortgage always goes last.

## Once a month

1. Make your payments.
2. Get them into the app.
3. Look at the balance on each loan's bill. On the Debt Payoff page, click **Edit** next to the loan and type the new
   balance. Your cards update by themselves when you import.

## Something looks wrong?

**A card says it shows a credit.** Its balance needs a minus sign. See [the one big rule](accounts.md#the-one-big-rule).

**A date says "Never at this rate".** The payment is too small to beat the interest. Pay more each month, or stop adding
new charges to the card.

**Your minimum payment went down.** Cards do this as you owe less. Click **Edit** and change **Minimum monthly payment**,
but leave **Amount in your monthly total** alone. That keeps your snowball big.

**You paid off a debt.** Hooray! Leave it in the list. If you remove it, its payment leaves your plan and your snowball
shrinks.

**Next:** [Your monthly check-in](monthly-check-in.md)
