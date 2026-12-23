-- Drop the clan, fixture and feedback tables in the shapes the first 001
-- created (#138). They are always empty: on those shapes the lobby failed
-- at startup. feedback.py, clans.py and fixtures.py then recreate them.
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM information_schema.columns
               WHERE table_schema = current_schema()
                 AND table_name = 'clan_members' AND column_name = 'tag') THEN
        DROP TABLE IF EXISTS fixtures, clan_invites, clan_members, clans;
    END IF;
    IF EXISTS (SELECT 1 FROM information_schema.columns
               WHERE table_schema = current_schema()
                 AND table_name = 'feedback_codes' AND column_name = 'email') THEN
        DROP TABLE feedback_codes;
    END IF;
    IF EXISTS (SELECT 1 FROM information_schema.columns
               WHERE table_schema = current_schema()
                 AND table_name = 'feedback_images' AND column_name = 'data') THEN
        DROP TABLE feedback_images;
    END IF;
END $$;
