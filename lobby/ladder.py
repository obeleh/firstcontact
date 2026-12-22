"""Elo clan ladder. Ratings are replayed from counted ranked results, so they are reproducible."""
INITIAL = 1500
K = 32
# A result counts once confirmed, or 72 hours after an undisputed report.
COUNTED = "(f.status='agreed' AND (f.confirmed OR (f.reported_at < now()-interval '72 hours' AND NOT f.disputed)))"
COUNTED_AT = "coalesce(f.confirmed_at, f.reported_at + interval '72 hours', f.starts)"


def outcome(home, home_score, away_score, forfeit_by):
    """The home clan's score: 1 for a win, 0.5 for a draw and 0 for a loss."""
    if forfeit_by is not None:
        return 0.0 if forfeit_by == home else 1.0
    return 1.0 if home_score > away_score else 0.5 if home_score == away_score else 0.0


def replay(conn):
    """Return ratings and [won, drawn, lost] per clan id, and the home clan's change per fixture."""
    ratings, records, changes = {}, {}, {}
    for fixture, home, away, home_score, away_score, forfeit_by in conn.execute(f"""
        SELECT f.id, f.home, f.away, f.home_score, f.away_score, f.forfeit_by FROM fixtures f
        WHERE f.ranked AND {COUNTED} ORDER BY {COUNTED_AT}, f.id
    """):
        score = outcome(home, home_score, away_score, forfeit_by)
        a, b = ratings.get(home, INITIAL), ratings.get(away, INITIAL)
        delta = round(K * (score - 1 / (1 + 10 ** ((b - a) / 400))))
        ratings[home], ratings[away] = a + delta, b - delta
        changes[fixture] = delta
        for clan, result in ((home, score), (away, 1 - score)):
            records.setdefault(clan, [0, 0, 0])[{1.0: 0, 0.5: 1, 0.0: 2}[result]] += 1
    return ratings, records, changes


def table(conn):
    ratings, records, _ = replay(conn)
    entries = []
    for clan, name, tag in conn.execute("""
        SELECT c.id, c.name, c.tag FROM clans c WHERE EXISTS (SELECT 1 FROM clan_members m WHERE m.clan=c.id)
    """):
        won, drawn, lost = records.get(clan, [0, 0, 0])
        entries.append({"name": name, "tag": tag, "rating": ratings.get(clan, INITIAL),
                        "played": won + drawn + lost, "won": won, "drawn": drawn, "lost": lost})
    return sorted(entries, key=lambda entry: (-entry["rating"], -entry["played"], entry["name"].lower()))
