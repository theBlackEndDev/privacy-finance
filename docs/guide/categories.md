# Sort your spending

Sorting tells you what your money went to. A **category** is a kind of spending, like Food or Utilities. *Utilities*
means things like power and water.

**You need:** some transactions. A **transaction** is one time money came in or went out.
[Bring in your bank history](import.md) if you have none.

## Add your own category

The app starts with a list of categories. You can add more.

1. Click **Categories** on the left.
2. Click **+ Add Category**.
3. Type a **Category Name**, like *Pets*.
4. Pick the **Type**. **Expense** is for money you spend. **Income** is for money you get.
5. For an **Expense**, pick a **Group**, or leave **No group**. [Groups](#put-categories-in-groups) are explained next.
6. Pick a color and click **Save**.

## Put categories in groups

A **group** holds categories that belong together. The app starts with groups like **Essentials** and **Lifestyle**.
Groups are how the [Budgets](budgets.md#make-your-budget) page is laid out.

1. Click **Categories** on the left.
2. Click **+ Add Group**.
3. Type a **Group Name**, like *Pets*, and click **Save**.

![The Categories page with the Add Group button marked and the Essentials group below](images/categories-groups.png)

To put a category in a group, click **Edit** next to the category, pick from **Group**, and click **Save**.

You can also make a group while you add or edit a category. In **Group**, pick **+ New group…**, type a **New group
name**, and click **Save**.

![A new category called Pet Food going into a new group called Pets](images/categories-group-pick.png)

**Rename** next to a group changes its name. **Delete** next to a group removes only the group. Its categories are
kept. They move to **Ungrouped**, or just sit in the list if you have no groups left.

Only spending categories have groups. **Income** categories are listed on their own.

## Put a purchase in a category

1. Click **Transactions** on the left.
2. Click the purchase.
3. Pick from **Category**.
4. Click **Save**.

![A power bill with Utilities picked as its category](images/categories-pick.png)

## Let the app sort for you

A **rule** says: "When you see this name, put it in this category." You make it once.

1. Click **Rules** on the left.
2. Click **+ New Rule**.
3. **Rule Name** is any name you like. Ours is *Sunny Market is food*.
4. Leave **Match Field** on **Payee** and **Match Type** on **Contains**. *Payee* means who got the money. A rule can
   also match the **Amount**, typed in dollars, like `12.50`.
5. In **Pattern**, type part of the store's name. We typed `Sunny`. Big and small letters don't matter.
6. In **Assign Category**, pick the category. Ours is **Food**.
7. Click **Create Rule**.

![The new rule form filled in for Sunny Market](images/categories-rule-form.png)

Want to check the rule first? Click the 🔍 next to it. It shows what the rule matches. Ours found 2 purchases.

## Sort your old purchases too

A new rule waits. It sorts new things when you [import](import.md) them from your bank.

For things that are already in the app, click **Apply Rules**. It only fills in the ones that say **Uncategorized**,
which means "not sorted yet". It never changes a category that's already there.

Click **Apply Rules** also after you type something in yourself.

![The rule list with Apply Rules marked, showing the rule was used 2 times](images/categories-rules.png)

**Applied** shows how many times the rule was used. Ours says 2.

If two rules match the same purchase, the one higher in the list wins. Use ▲ and ▼ to move a rule. Click **Active** to
turn a rule off for a while.

## Add a tag

A **tag** is an extra sticker. A purchase has one category, but it can have many tags. We added *Party* to food we
bought for a party.

1. Click **Transactions**, then click the purchase.
2. Under **Tags**, click **+ Add tag**.
3. Type the tag. Then click **+ Create** and your word, or tick a tag you made before.

The tag is saved right away. To see how much each tag cost, click **Reports**, then **Tags**.

## Split one purchase

Sometimes one trip to the store is two kinds of spending. We spent $61.35 at Sunny Market. Of that, $20.00 was
shopping, not food.

1. Click **Transactions**, then click the purchase.
2. Click **Split Transaction**.
3. In the first row, pick **Food** and type `41.35`.
4. Click **+ Add row**. Pick **Shopping** and type `20.00`.
5. The numbers at the bottom must match, like **$61.35 / $61.35**.
6. Click **Save Splits**.

![The split with 41.35 for Food and 20.00 for Shopping, and a Party tag](images/categories-split.png)

The list now says **Split** next to the name. It still shows the first category there, but your budget counts each part
on its own.

## Something looks wrong?

**Save Splits is gray.** The parts don't add up to the total, or a row has no category.

**You can't change the amount.** A split purchase keeps its total. Open it, click **Remove Splits**, then **Remove**.
Now you can change it.

**A rule did nothing.** Check the spelling in **Pattern**. Make sure the rule says **Active**. Then click **Apply Rules**.

**You deleted a category.** The purchases that used it are not gone. They say **Uncategorized** now, so sort them again.

**Next:** [Plan your bills and budget](budgets.md)
