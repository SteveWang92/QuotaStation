-- What a session's `model_costs` holds, stated by the row itself:
--   'split'  what each model cost when the session was priced;
--   'scaled' a total stored without its split, spread across the models by what they cost
--            when it was converted, which a day row may still turn back into a split;
--   'kept'   such a total once a build has found it cannot be split again: a model was
--            repriced since, or no day row fixes what the models cost.
-- NULL while `model_costs` is. A scaled total carries the revision of the one catalog that
-- priced sessions while they stored totals only, which is what marks it here.
ALTER TABLE session_costs ADD COLUMN split_kind TEXT;
UPDATE session_costs SET split_kind = CASE
    WHEN model_costs IS NULL THEN NULL
    WHEN pricing_catalog_revision = 'ba917681461b1ad04d30f91da26e75b3521996f3' THEN 'scaled'
    ELSE 'split'
END;
